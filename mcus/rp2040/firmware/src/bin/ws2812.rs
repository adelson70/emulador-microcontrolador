//! WS2812 por PIO (o programa do pico-examples), GP16, 800 kHz: manda 3 pixels
//! (vermelho, verde, azul) e para.
#![no_std]
#![no_main]

use hal::pac;
use hal::pio::{PIOExt, PinDir, ShiftDirection};
use panic_halt as _;
use rp2040_hal as hal;

#[link_section = ".boot2"]
#[used]
pub static BOOT2_FIRMWARE: [u8; 256] = rp2040_boot2::BOOT_LOADER_GENERIC_03H;

const XTAL_HZ: u32 = 12_000_000;
const PINO: u8 = 16;

#[hal::entry]
fn main() -> ! {
    let mut pac = pac::Peripherals::take().unwrap();
    let mut watchdog = hal::Watchdog::new(pac.WATCHDOG);
    let _clocks = hal::clocks::init_clocks_and_plls(
        XTAL_HZ,
        pac.XOSC,
        pac.CLOCKS,
        pac.PLL_SYS,
        pac.PLL_USB,
        &mut pac.RESETS,
        &mut watchdog,
    )
    .unwrap();
    let sio = hal::Sio::new(pac.SIO);
    let pinos = hal::gpio::Pins::new(
        pac.IO_BANK0,
        pac.PADS_BANK0,
        sio.gpio_bank0,
        &mut pac.RESETS,
    );
    let _pino = pinos.gpio16.into_function::<hal::gpio::FunctionPio0>();

    let programa = pio::pio_asm!(
        ".side_set 1",
        ".wrap_target",
        "bitloop:",
        "    out x, 1       side 0 [2]",
        "    jmp !x do_zero side 1 [1]",
        "    jmp bitloop    side 1 [4]",
        "do_zero:",
        "    nop            side 0 [4]",
        ".wrap",
    );
    let (mut pio, sm0, _, _, _) = pac.PIO0.split(&mut pac.RESETS);
    let instalado = pio.install(&programa.program).unwrap();
    // 125 MHz / (800 kHz * 10 ciclos por bit) = 15,625
    let (mut sm, _rx, mut tx) = hal::pio::PIOBuilder::from_installed_program(instalado)
        .side_set_pin_base(PINO)
        .out_shift_direction(ShiftDirection::Left)
        .autopull(true)
        .pull_threshold(24)
        .clock_divisor_fixed_point(15, 160)
        .build(sm0);
    sm.set_pindirs([(PINO, PinDir::Output)]);
    let _sm = sm.start();
    // GRB nos 24 bits de cima
    for cor in [0x00ff_0000u32, 0xff00_0000, 0x0000_ff00] {
        while !tx.write(cor) {}
    }
    loop {
        cortex_m::asm::wfi();
    }
}
