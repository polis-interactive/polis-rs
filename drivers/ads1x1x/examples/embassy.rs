//! ADS1015 joystick sampling: GP12 SDA, GP13 SCL, ADDR grounded (0x48).
//! AIN0 = X, AIN1 = Y. Non-wireless Pico LED lights when either axis leaves center.
//! Simplified from ControlCode/ads1015-rs/example/embassy-rp; see PROVENANCE.md.
#![no_std]
#![no_main]

use defmt_rtt as _;
use embassy_executor::Spawner;
use embassy_rp::{
    bind_interrupts,
    gpio::{Level, Output},
    i2c, peripherals,
};
use embassy_time::{Delay, Timer};
use panic_probe as _;
use polis_ads1x1x::{Address, Ads1015, Channel, Config, FullScaleRange, model::DataRate12Bit};

bind_interrupts!(struct Irqs {
    I2C0_IRQ => i2c::InterruptHandler<peripherals::I2C0>;
});

#[embassy_executor::main(
    executor = "embassy_rp::executor::Executor",
    entry = "cortex_m_rt::entry"
)]
async fn main(_spawner: Spawner) {
    let p = embassy_rp::init(Default::default());
    // GP25 is the onboard LED on non-wireless Pico/Pico 2 boards.
    let mut status = Output::new(p.PIN_25, Level::Low);
    for _ in 0..3 {
        status.set_high();
        Timer::after_millis(150).await;
        status.set_low();
        Timer::after_millis(150).await;
    }
    // External pull-ups to 3.3 V are required on SDA and SCL.
    let mut config = i2c::Config::default();
    config.frequency = 100_000;
    config.sda_pullup = false;
    config.scl_pullup = false;
    let bus = i2c::I2c::new_async(p.I2C0, p.PIN_13, p.PIN_12, Irqs, config);
    let mut adc = Ads1015::new(bus, Address::Ground);
    adc.configure_async(Config {
        range: FullScaleRange::V4_096,
        data_rate: DataRate12Bit::Sps1600,
        ..Default::default()
    })
    .await
    .unwrap();

    loop {
        // Trigger and poll one conversion; no ALERT/RDY pin is needed.
        let x = adc
            .read_one_shot_async(Channel::Single0, &mut Delay, 200)
            .await
            .unwrap();
        let y = adc
            .read_one_shot_async(Channel::Single1, &mut Delay, 200)
            .await
            .unwrap();
        // At +/-4.096 V, ADS1015 counts are 2 mV. The BSP's nominal
        // 3.3 V joystick center is 825 counts; allow +/-200 counts here.
        // This wide visual-test window is not application calibration/debounce.
        if !(625..=1025).contains(&x) || !(625..=1025).contains(&y) {
            status.set_high();
        } else {
            status.set_low();
        }
        defmt::info!("AIN0/X: {} counts; AIN1/Y: {} counts", x, y);
        Timer::after_millis(20).await;
    }
}
