use std::io::{self, Read, Write};
use std::time::Duration;

const BAUD_RATE: u32 = 115_200;
const READ_TIMEOUT: Duration = Duration::from_secs(2);

pub trait SerialPortOps: Read + Write + Send {
    fn set_timeout(&mut self, timeout: Duration) -> io::Result<()>;
    /// Discard any buffered bytes the device sent before our next command. The
    /// telelogger firmware shares this UART and prints async telemetry between
    /// replies; draining first stops that stale chatter from being read as the
    /// response to the command we are about to send. Default is a no-op so test
    /// mocks need not implement it; real ports override.
    fn clear_input(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub struct RealSerialPort {
    inner: Box<dyn serialport::SerialPort>,
}

impl RealSerialPort {
    pub fn open(port_path: &str) -> io::Result<Self> {
        log::debug!(
            "opening serial port {port_path} @ {BAUD_RATE} baud (timeout {READ_TIMEOUT:?})"
        );
        let mut inner = serialport::new(port_path, BAUD_RATE)
            .timeout(READ_TIMEOUT)
            .open()
            .map_err(|e| {
                log::error!("failed to open serial port {port_path}: {e}");
                io::Error::other(e.to_string())
            })?;
        // Leave the ESP32 control lines in "run" mode. The CH340 auto-reset
        // circuit wires RTS->EN and DTR->GPIO0; deasserting both keeps the MCU
        // out of reset and out of the ROM bootloader so the app firmware runs.
        if let Err(e) = inner.write_request_to_send(false) {
            log::debug!("could not set RTS on {port_path}: {e}");
        }
        if let Err(e) = inner.write_data_terminal_ready(false) {
            log::debug!("could not set DTR on {port_path}: {e}");
        }
        // The DTR/RTS toggle on open resets the ESP32 on many boards; give it a
        // moment, then drain the bootloader banner so it can't corrupt the
        // first reply.
        std::thread::sleep(Duration::from_millis(150));
        match inner.clear(serialport::ClearBuffer::Input) {
            Ok(()) => log::debug!("cleared input buffer on {port_path}"),
            Err(e) => log::warn!("could not clear input buffer on {port_path}: {e}"),
        }
        log::info!("serial port {port_path} opened");
        Ok(Self { inner })
    }
}

impl Read for RealSerialPort {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

impl Write for RealSerialPort {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl SerialPortOps for RealSerialPort {
    fn set_timeout(&mut self, timeout: Duration) -> io::Result<()> {
        self.inner
            .set_timeout(timeout)
            .map_err(|e| io::Error::other(e.to_string()))
    }

    fn clear_input(&mut self) -> io::Result<()> {
        self.inner
            .clear(serialport::ClearBuffer::Input)
            .map_err(|e| io::Error::other(e.to_string()))
    }
}
