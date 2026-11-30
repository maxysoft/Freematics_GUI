use serde::Serialize;
use serialport::{SerialPortInfo, SerialPortType};

const CH341_VENDOR_ID: u16 = 0x1a86;
const CH341_PRODUCT_ID: u16 = 0x7523;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DeviceInfo {
    pub vendor_id: u16,
    pub product_id: u16,
    pub product_name: String,
    pub manufacturer: String,
    pub port_path: String,
}

pub fn detect_devices() -> Vec<DeviceInfo> {
    ch341_devices(serialport::available_ports().unwrap_or_default())
}

fn ch341_devices(ports: Vec<SerialPortInfo>) -> Vec<DeviceInfo> {
    ports
        .into_iter()
        .filter_map(|p| match p.port_type {
            SerialPortType::UsbPort(usb) if usb.vid == CH341_VENDOR_ID && usb.pid == CH341_PRODUCT_ID => {
                Some(DeviceInfo {
                    vendor_id: usb.vid,
                    product_id: usb.pid,
                    product_name: usb.product.unwrap_or_else(|| "USB Serial".into()),
                    manufacturer: usb.manufacturer.unwrap_or_default(),
                    port_path: p.port_name,
                })
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serialport::UsbPortInfo;

    fn usb(vid: u16, pid: u16, port: &str) -> SerialPortInfo {
        SerialPortInfo {
            port_name: port.into(),
            port_type: SerialPortType::UsbPort(UsbPortInfo {
                vid,
                pid,
                serial_number: None,
                manufacturer: Some("QinHeng".into()),
                product: None,
            }),
        }
    }

    #[test]
    fn detects_ch341_by_vid_pid() {
        let result = ch341_devices(vec![usb(CH341_VENDOR_ID, CH341_PRODUCT_ID, "COM3")]);
        assert_eq!(
            result,
            vec![DeviceInfo {
                vendor_id: CH341_VENDOR_ID,
                product_id: CH341_PRODUCT_ID,
                product_name: "USB Serial".into(),
                manufacturer: "QinHeng".into(),
                port_path: "COM3".into(),
            }]
        );
        assert!(ch341_devices(vec![]).is_empty());
    }

    #[test]
    fn filters_non_ch341_ports() {
        let ports = vec![
            usb(0x1234, 0x5678, "COM1"),
            SerialPortInfo { port_name: "/dev/ttyS0".into(), port_type: SerialPortType::Unknown },
            usb(CH341_VENDOR_ID, CH341_PRODUCT_ID, "COM3"),
            usb(CH341_VENDOR_ID, CH341_PRODUCT_ID, "COM4"),
        ];
        let paths: Vec<String> = ch341_devices(ports).into_iter().map(|d| d.port_path).collect();
        assert_eq!(paths, ["COM3", "COM4"]);
    }
}
