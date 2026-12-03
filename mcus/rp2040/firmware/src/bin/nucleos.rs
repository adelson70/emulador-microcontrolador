//! Dois núcleos: o núcleo 1 soma 1 a cada número que recebe pelo FIFO do SIO e devolve;
//! o núcleo 0 manda 1..=5 e escreve as respostas na UART0.
#![no_std]
#![no_main]

use fugit::RateExtU32;
use hal::multicore::{Multicore, Stack};
use hal::pac;
use hal::uart::{DataBits, StopBits, UartConfig, UartPeripheral};
use hal::Clock;
use panic_halt as _;
use rp2040_hal as hal;

#[link_section = ".boot2"]
#[used]
pub static BOOT2_FIRMWARE: [u8; 256] = rp2040_boot2::BOOT_LOADER_GENERIC_03H;

const XTAL_HZ: u32 = 12_000_000;

static PILHA_NUCLEO1: Stack<1024> = Stack::new();

fn nucleo1() {
    let pac = unsafe { pac::Peripherals::steal() };
    let mut sio = hal::Sio::new(pac.SIO);
    loop {
        let n = sio.fifo.read_blocking();
        sio.fifo.write_blocking(n + 1);
    }
}

#[hal::entry]
fn main() -> ! {
    let mut pac = pac::Peripherals::take().unwrap();
    let mut watchdog = hal::Watchdog::new(pac.WATCHDOG);
    let clocks = hal::clocks::init_clocks_and_plls(
        XTAL_HZ,
        pac.XOSC,
        pac.CLOCKS,
        pac.PLL_SYS,
        pac.PLL_USB,
        &mut pac.RESETS,
        &mut watchdog,
    )
    .unwrap();
    let mut sio = hal::Sio::new(pac.SIO);
    let pinos = hal::gpio::Pins::new(
        pac.IO_BANK0,
        pac.PADS_BANK0,
        sio.gpio_bank0,
        &mut pac.RESETS,
    );
    let pinos_uart = (
        pinos.gpio0.into_function::<hal::gpio::FunctionUart>(),
        pinos.gpio1.into_function::<hal::gpio::FunctionUart>(),
    );
    let uart = UartPeripheral::new(pac.UART0, pinos_uart, &mut pac.RESETS)
        .enable(
            UartConfig::new(115_200.Hz(), DataBits::Eight, None, StopBits::One),
            clocks.peripheral_clock.freq(),
        )
        .unwrap();

    let mut mc = Multicore::new(&mut pac.PSM, &mut pac.PPB, &mut sio.fifo);
    let nucleos = mc.cores();
    if nucleos[1]
        .spawn(PILHA_NUCLEO1.take().unwrap(), nucleo1)
        .is_err()
    {
        uart.write_full_blocking(b"nucleo 1 nao respondeu\r\n");
    }
    uart.write_full_blocking(b"nucleo1:");
    for n in 1..=5u32 {
        sio.fifo.write_blocking(n);
        let r = sio.fifo.read_blocking();
        uart.write_full_blocking(&[b' ', b'0' + r as u8]);
    }
    uart.write_full_blocking(b"\r\n");
    loop {
        cortex_m::asm::wfi();
    }
}
