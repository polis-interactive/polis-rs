//! Answer ArtPoll and receive ArtDmx over a W5500 on SPI0 to drive CCT on GP2.
//! The Pico obtains an IPv4 address via DHCP and reports it over RTT.
#![no_std]
#![no_main]

use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_net::{
    Config, StackResources,
    udp::{PacketMetadata, UdpSocket},
};
use embassy_rp::{
    bind_interrupts,
    clocks::RoscRng,
    dma,
    gpio::{Input, Level, Output, Pull},
    peripherals, pio, spi,
};
use embassy_time::{Delay, Duration};
use embedded_hal_bus::spi::ExclusiveDevice;
use panic_probe as _;
use polis_artnet_embassy::protocol::{MAX_PACKET_LEN, PORT};
use polis_id::Id;
use polis_pio_ws2813::{PioWs2813, PioWs2813Program};
use polis_w5500::{State, W5500};
mod support;

const IC_COUNT: usize = 60;
const UNIVERSE: u16 = 0;
const FIRST_CHANNEL: usize = 1;

bind_interrupts!(struct Irqs {
    PIO0_IRQ_0 => pio::InterruptHandler<peripherals::PIO0>;
    DMA_IRQ_0 => dma::InterruptHandler<peripherals::DMA_CH0>,
        dma::InterruptHandler<peripherals::DMA_CH1>,
        dma::InterruptHandler<peripherals::DMA_CH2>;
});

#[embassy_executor::main(
    executor = "embassy_rp::executor::Executor",
    entry = "cortex_m_rt::entry"
)]
async fn main(_spawner: Spawner) {
    let p = embassy_rp::init(Default::default());
    #[cfg(feature = "rp2040")]
    let id = {
        let mut flash =
            embassy_rp::flash::Flash::<_, _, { 2 * 1024 * 1024 }>::new_blocking(p.FLASH);
        Id::from_flash(&mut flash)
    };
    #[cfg(feature = "rp235xa")]
    let id = Id::from_otp();
    let id = id.expect("failed to read board identity");
    let mac = id.local_mac();
    defmt::info!("Device {} MAC {=[u8]:02x}", defmt::Display2Format(&id), mac);
    let mut pio = pio::Pio::new(p.PIO0, Irqs);
    let program = PioWs2813Program::new(&mut pio.common);
    let mut strip = PioWs2813::<_, 0, IC_COUNT>::new(
        &mut pio.common,
        pio.sm0,
        p.DMA_CH0,
        Irqs,
        p.PIN_2,
        &program,
    );
    let reset = Output::new(p.PIN_21, Level::Low);
    let cs = Output::new(p.PIN_17, Level::High);
    let interrupt = Input::new(p.PIN_20, Pull::Up);
    let mut spi_config = spi::Config::default();
    spi_config.frequency = 8_000_000;
    let spi = spi::Spi::new(
        p.SPI0, p.PIN_18, p.PIN_19, p.PIN_16, p.DMA_CH1, p.DMA_CH2, Irqs, spi_config,
    );
    let spi = ExclusiveDevice::new(spi, cs, Delay).unwrap();
    let mut state = State::<4, 2>::new();
    let (driver, ethernet) = W5500::new(spi, interrupt, reset)
        .start(&mut state, mac)
        .await
        .unwrap();
    // One socket for DHCP and one for Art-Net.
    let mut resources = StackResources::<2>::new();
    let config = Config::dhcpv4(Default::default());
    let (stack, mut runner) = embassy_net::new(driver, config, &mut resources, RoscRng.next_u64());
    let lease_log = async {
        loop {
            stack.wait_config_up().await;
            if let Some(config) = stack.config_v4() {
                defmt::info!(
                    "Art-Net listening on {}:{}",
                    defmt::Display2Format(&config.address.address()),
                    PORT
                );
            }
            stack.wait_config_down().await;
            defmt::warn!("IPv4 lease lost, waiting for DHCP");
        }
    };
    let (mut rx_meta, mut tx_meta) = ([PacketMetadata::EMPTY; 4], [PacketMetadata::EMPTY; 1]);
    let (mut rx_buf, mut tx_buf) = ([0; MAX_PACKET_LEN * 4], [0; MAX_PACKET_LEN]);
    let mut socket = UdpSocket::new(stack, &mut rx_meta, &mut rx_buf, &mut tx_meta, &mut tx_buf);
    // A wildcard bind remains valid as leases change.
    socket.bind(PORT).unwrap();
    let udp_task = async {
        let mut fixture = support::Fixture::new(UNIVERSE, FIRST_CHANNEL);
        let mut frames = [[0u32; IC_COUNT]; 2];
        let mut replacements = 0;
        support::drive(
            &mut socket,
            &mut fixture,
            support::Responder::new(stack, mac, || {
                Duration::from_millis(RoscRng.next_u64() % 1001)
            }),
            async |words| {
                strip.write_packed(words).await;
                Ok::<_, core::convert::Infallible>(())
            },
            &mut frames,
            &mut replacements,
        )
        .await
        .unwrap();
    };
    embassy_futures::join::join4(udp_task, runner.run(), ethernet.run(), lease_log).await;
}
