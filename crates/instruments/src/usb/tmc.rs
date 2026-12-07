//! USBTMC instruments on the bus: listing them and claiming their interface for
//! `usbtmc::UsbtmcLink`. A device is one when an interface has class 0xFE, subclass 3.
//!
//! On Linux the kernel's `usbtmc` driver has the interface; it is detached while the
//! program holds it (as the VDS1022's serial driver is), which needs write access to
//! the device (a udev rule, docs/installation.md). On Windows the instrument needs the
//! WinUSB driver (Zadig), which takes it from the VISA vendors' own drivers.

#[cfg(any(target_os = "freebsd", feature = "libusb"))]
pub use libusb::{TmcBus, list, open_with};
#[cfg(not(any(target_os = "freebsd", feature = "libusb")))]
pub use native::{TmcBus, list, open_with};

use crate::usbtmc::{self, Endpoints, Found, Target, UsbFault};

/// Open the instrument and claim its USBTMC interface, taking it from the kernel's
/// driver where one has it.
pub fn open(target: &Target) -> Result<TmcBus, String> {
    open_with(target, true)
}

/// Open the instrument only if its interface is free: nothing is taken from a driver
/// of the system (the program only wants to ask it what it is).
pub fn open_if_free(target: &Target) -> Result<TmcBus, String> {
    open_with(target, false)
}

/// One interface's numbers as the descriptors give them.
struct Interface {
    number: u8,
    class: u8,
    subclass: u8,
    protocol: u8,
    /// Address, whether it is a bulk endpoint (else interrupt), largest packet.
    endpoints: Vec<(u8, bool, usize)>,
}

impl Interface {
    fn is_tmc(&self) -> bool {
        self.class == usbtmc::CLASS && self.subclass == usbtmc::SUBCLASS
    }
}

/// The USBTMC interface asked for (or the first), and its endpoints.
fn choose(interfaces: &[Interface], want: Option<u8>) -> Result<Endpoints, String> {
    let i =
        interfaces.iter().filter(|i| i.is_tmc()).find(|i| want.is_none_or(|w| w == i.number)).ok_or_else(
            || match want {
                Some(n) => format!("interface {n} is not a USBTMC interface"),
                None => "the device has no USBTMC interface".to_string(),
            },
        )?;
    let first = |pred: &dyn Fn(u8, bool) -> bool| i.endpoints.iter().find(|&&(a, bulk, _)| pred(a, bulk)).copied();
    let bulk_out = first(&|a, bulk| bulk && a & 0x80 == 0).ok_or("the USBTMC interface has no bulk OUT endpoint")?;
    let bulk_in = first(&|a, bulk| bulk && a & 0x80 != 0).ok_or("the USBTMC interface has no bulk IN endpoint")?;
    Ok(Endpoints {
        interface: i.number,
        protocol: i.protocol,
        bulk_out: bulk_out.0,
        bulk_in: bulk_in.0,
        in_packet: bulk_in.2.max(1),
        interrupt_in: first(&|a, bulk| !bulk && a & 0x80 != 0).map(|e| e.0),
    })
}

fn found(vendor: u16, product: u16, serial: Option<String>, name: Option<String>, i: &Interface) -> Found {
    Found {
        target: Target { vendor, product, serial, interface: None },
        name,
        usb488: i.protocol == usbtmc::PROTOCOL_USB488,
    }
}

#[cfg(not(any(target_os = "freebsd", feature = "libusb")))]
mod native {
    use std::time::Duration;

    use nusb::MaybeFuture;
    use nusb::descriptors::TransferType;
    use nusb::transfer::{Buffer, Bulk, ControlIn, ControlType, In, Interrupt, Out, TransferError};

    use super::*;
    use crate::usbtmc::{Bus, Direction, Recipient};

    fn fault(e: TransferError) -> UsbFault {
        match e {
            TransferError::Cancelled => UsbFault::Timeout,
            TransferError::Stall => UsbFault::Stall,
            TransferError::Disconnected => UsbFault::Gone("the instrument was unplugged".into()),
            e => UsbFault::Other(e.to_string()),
        }
    }

    fn name(maker: Option<&str>, product: Option<&str>) -> Option<String> {
        let s = [maker, product].into_iter().flatten().map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>();
        (!s.is_empty()).then(|| s.join(" "))
    }

    fn interfaces(config: &nusb::descriptors::ConfigurationDescriptor<'_>) -> Vec<Interface> {
        config
            .interfaces()
            .filter_map(|group| group.alt_settings().next())
            .map(|d| Interface {
                number: d.interface_number(),
                class: d.class(),
                subclass: d.subclass(),
                protocol: d.protocol(),
                endpoints: d
                    .endpoints()
                    .filter(|e| matches!(e.transfer_type(), TransferType::Bulk | TransferType::Interrupt))
                    .map(|e| (e.address(), e.transfer_type() == TransferType::Bulk, e.max_packet_size()))
                    .collect(),
            })
            .collect()
    }

    /// The USBTMC instruments plugged in. Where the system does not tell the
    /// interfaces without opening the device (Windows, for a device that is not
    /// composite) it is opened to read them.
    pub fn list() -> Vec<Found> {
        let Ok(devices) = nusb::list_devices().wait() else { return Vec::new() };
        let mut all = Vec::new();
        for d in devices {
            let known: Vec<Interface> = d
                .interfaces()
                .map(|i| Interface {
                    number: i.interface_number(),
                    class: i.class(),
                    subclass: i.subclass(),
                    protocol: i.protocol(),
                    endpoints: Vec::new(),
                })
                .collect();
            let known = if known.is_empty() && cfg!(windows) {
                let Ok(dev) = d.open().wait() else { continue };
                let Ok(config) = dev.active_configuration() else { continue };
                interfaces(&config)
            } else {
                known
            };
            let serial = d.serial_number().map(str::to_string);
            let n = name(d.manufacturer_string(), d.product_string());
            all.extend(
                known
                    .iter()
                    .filter(|i| i.is_tmc())
                    .take(1)
                    .map(|i| found(d.vendor_id(), d.product_id(), serial.clone(), n.clone(), i)),
            );
        }
        all
    }

    /// A claimed USBTMC interface.
    pub struct TmcBus {
        intf: nusb::Interface,
        out_ep: nusb::Endpoint<Bulk, Out>,
        in_ep: nusb::Endpoint<Bulk, In>,
        int_ep: Option<nusb::Endpoint<Interrupt, In>>,
        endpoints: Endpoints,
    }

    /// Open the instrument and claim its USBTMC interface; with `detach`, taking it
    /// from the kernel's driver where one has it.
    pub fn open_with(target: &Target, detach: bool) -> Result<TmcBus, String> {
        let devices = nusb::list_devices().wait().map_err(|e| format!("could not list USB devices: {e}"))?;
        let info = devices
            .into_iter()
            .find(|d| target.matches(d.vendor_id(), d.product_id(), d.serial_number()))
            .ok_or_else(|| format!("{}: no such instrument plugged in", target.connection()))?;
        let dev = info.open().wait().map_err(|e| format!("could not open the instrument: {e}"))?;
        let config = dev.active_configuration().map_err(|e| format!("could not read its USB setup: {e}"))?;
        let endpoints = choose(&interfaces(&config), target.interface)?;
        let number = endpoints.interface;
        let claimed = if detach { dev.detach_and_claim_interface(number).wait().ok() } else { None };
        let intf = claimed
            .map(Ok)
            .unwrap_or_else(|| dev.claim_interface(number).wait())
            .map_err(|e| format!("could not claim the instrument's USBTMC interface: {e}"))?;
        let out_ep = intf.endpoint::<Bulk, Out>(endpoints.bulk_out).map_err(|e| format!("bulk OUT: {e}"))?;
        let in_ep = intf.endpoint::<Bulk, In>(endpoints.bulk_in).map_err(|e| format!("bulk IN: {e}"))?;
        let int_ep = endpoints.interrupt_in.and_then(|a| intf.endpoint::<Interrupt, In>(a).ok());
        let endpoints =
            Endpoints { interrupt_in: int_ep.as_ref().map(|_| endpoints.interrupt_in.unwrap_or(0)), ..endpoints };
        Ok(TmcBus { intf, out_ep, in_ep, int_ep, endpoints })
    }

    impl Bus for TmcBus {
        fn endpoints(&self) -> Endpoints {
            self.endpoints
        }

        fn bulk_out(&mut self, data: &[u8], timeout: Duration) -> Result<(), UsbFault> {
            let mut buf = Buffer::new(data.len());
            buf.extend_from_slice(data);
            self.out_ep.transfer_blocking(buf, timeout).status.map_err(fault)
        }

        fn bulk_in(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>, UsbFault> {
            let c = self.in_ep.transfer_blocking(Buffer::new(len), timeout);
            c.status.map_err(fault)?;
            let mut v = c.buffer.into_vec();
            v.truncate(c.actual_len);
            Ok(v)
        }

        fn interrupt_in(&mut self, timeout: Duration) -> Result<Vec<u8>, UsbFault> {
            let ep = self.int_ep.as_mut().ok_or_else(|| UsbFault::Other("no interrupt endpoint".into()))?;
            let len = ep.max_packet_size().max(2);
            let c = ep.transfer_blocking(Buffer::new(len), timeout);
            c.status.map_err(fault)?;
            let mut v = c.buffer.into_vec();
            v.truncate(c.actual_len);
            Ok(v)
        }

        fn control_in(
            &mut self,
            recipient: Recipient,
            request: u8,
            value: u16,
            index: u16,
            length: u16,
            timeout: Duration,
        ) -> Result<Vec<u8>, UsbFault> {
            let recipient = match recipient {
                Recipient::Interface => nusb::transfer::Recipient::Interface,
                Recipient::Endpoint => nusb::transfer::Recipient::Endpoint,
            };
            let data = ControlIn { control_type: ControlType::Class, recipient, request, value, index, length };
            self.intf.control_in(data, timeout).wait().map_err(fault)
        }

        fn clear_halt(&mut self, which: Direction) -> Result<(), UsbFault> {
            let done = match which {
                Direction::Out => self.out_ep.clear_halt().wait(),
                Direction::In => self.in_ep.clear_halt().wait(),
            };
            done.map_err(|e| UsbFault::Other(format!("clearing the endpoint: {e}")))
        }
    }
}

#[cfg(any(target_os = "freebsd", feature = "libusb"))]
mod libusb {
    use std::time::Duration;

    use rusb::{DeviceHandle, GlobalContext, TransferType};

    use super::*;
    use crate::usbtmc::{Bus, Direction, Recipient};

    fn fault(e: rusb::Error) -> UsbFault {
        match e {
            rusb::Error::Timeout => UsbFault::Timeout,
            rusb::Error::Pipe => UsbFault::Stall,
            rusb::Error::NoDevice => UsbFault::Gone("the instrument was unplugged".into()),
            e => UsbFault::Other(e.to_string()),
        }
    }

    fn interfaces(device: &rusb::Device<GlobalContext>) -> Vec<Interface> {
        let Ok(config) = device.active_config_descriptor() else { return Vec::new() };
        config
            .interfaces()
            .filter_map(|i| i.descriptors().next())
            .map(|d| Interface {
                number: d.interface_number(),
                class: d.class_code(),
                subclass: d.sub_class_code(),
                protocol: d.protocol_code(),
                endpoints: d
                    .endpoint_descriptors()
                    .filter(|e| matches!(e.transfer_type(), TransferType::Bulk | TransferType::Interrupt))
                    .map(|e| (e.address(), e.transfer_type() == TransferType::Bulk, usize::from(e.max_packet_size())))
                    .collect(),
            })
            .collect()
    }

    /// The USBTMC instruments plugged in. Serial numbers and names are left out:
    /// reading them means opening the device, which FreeBSD allows only root.
    pub fn list() -> Vec<Found> {
        let Ok(devices) = rusb::devices() else { return Vec::new() };
        devices
            .iter()
            .filter_map(|d| {
                let x = d.device_descriptor().ok()?;
                let all = interfaces(&d);
                let i = all.iter().find(|i| i.is_tmc())?;
                Some(found(x.vendor_id(), x.product_id(), None, None, i))
            })
            .collect()
    }

    /// A claimed USBTMC interface; closing the handle releases it.
    pub struct TmcBus {
        handle: DeviceHandle<GlobalContext>,
        endpoints: Endpoints,
    }

    pub fn open_with(target: &Target, detach: bool) -> Result<TmcBus, String> {
        let devices = rusb::devices().map_err(|e| format!("could not list USB devices: {e}"))?;
        let mut why = format!("{}: no such instrument plugged in", target.connection());
        for device in devices.iter() {
            let Ok(x) = device.device_descriptor() else { continue };
            if !target.matches(x.vendor_id(), x.product_id(), target.serial.as_deref()) {
                continue;
            }
            let handle = match device.open() {
                Ok(h) => h,
                Err(e) => {
                    why = format!("could not open the instrument: {e}");
                    continue;
                }
            };
            if let Some(want) = &target.serial
                && handle.read_serial_number_string_ascii(&x).ok().as_deref() != Some(want.as_str())
            {
                continue;
            }
            let endpoints = choose(&interfaces(&device), target.interface)?;
            let number = endpoints.interface;
            // As for the VDS1022: a plain claim first, as FreeBSD refuses one that may
            // detach a driver to all but root.
            handle
                .claim_interface(number)
                .or_else(|e| {
                    if !detach {
                        return Err(e);
                    }
                    let _ = handle.set_auto_detach_kernel_driver(true);
                    handle.claim_interface(number)
                })
                .map_err(|e| format!("could not claim the instrument's USBTMC interface: {e}"))?;
            return Ok(TmcBus { handle, endpoints });
        }
        Err(why)
    }

    /// libusb waits for ever when the timeout is zero.
    fn at_least_1ms(timeout: Duration) -> Duration {
        timeout.max(Duration::from_millis(1))
    }

    impl Bus for TmcBus {
        fn endpoints(&self) -> Endpoints {
            self.endpoints
        }

        fn bulk_out(&mut self, data: &[u8], timeout: Duration) -> Result<(), UsbFault> {
            let sent = self.handle.write_bulk(self.endpoints.bulk_out, data, at_least_1ms(timeout)).map_err(fault)?;
            if sent != data.len() {
                return Err(UsbFault::Other(format!("only {sent} of {} bytes sent", data.len())));
            }
            Ok(())
        }

        fn bulk_in(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>, UsbFault> {
            let mut v = vec![0; len];
            let n = self.handle.read_bulk(self.endpoints.bulk_in, &mut v, at_least_1ms(timeout)).map_err(fault)?;
            v.truncate(n);
            Ok(v)
        }

        fn interrupt_in(&mut self, timeout: Duration) -> Result<Vec<u8>, UsbFault> {
            let ep = self.endpoints.interrupt_in.ok_or_else(|| UsbFault::Other("no interrupt endpoint".into()))?;
            let mut v = vec![0; 64];
            let n = self.handle.read_interrupt(ep, &mut v, at_least_1ms(timeout)).map_err(fault)?;
            v.truncate(n);
            Ok(v)
        }

        fn control_in(
            &mut self,
            recipient: Recipient,
            request: u8,
            value: u16,
            index: u16,
            length: u16,
            timeout: Duration,
        ) -> Result<Vec<u8>, UsbFault> {
            let recipient = match recipient {
                Recipient::Interface => rusb::Recipient::Interface,
                Recipient::Endpoint => rusb::Recipient::Endpoint,
            };
            let kind = rusb::request_type(rusb::Direction::In, rusb::RequestType::Class, recipient);
            let mut v = vec![0; usize::from(length)];
            let n =
                self.handle.read_control(kind, request, value, index, &mut v, at_least_1ms(timeout)).map_err(fault)?;
            v.truncate(n);
            Ok(v)
        }

        fn clear_halt(&mut self, which: Direction) -> Result<(), UsbFault> {
            let ep = match which {
                Direction::Out => self.endpoints.bulk_out,
                Direction::In => self.endpoints.bulk_in,
            };
            self.handle.clear_halt(ep).map_err(fault)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interface(number: u8, class: u8, endpoints: &[(u8, bool, usize)]) -> Interface {
        Interface { number, class, subclass: 3, protocol: 1, endpoints: endpoints.to_vec() }
    }

    #[test]
    fn the_usbtmc_interface_and_its_endpoints_are_chosen() {
        let all = [
            interface(0, 0xFF, &[(0x01, true, 64), (0x81, true, 64)]),
            interface(1, 0xFE, &[(0x83, false, 8), (0x02, true, 512), (0x82, true, 512)]),
        ];
        let e = choose(&all, None).unwrap();
        assert_eq!((e.interface, e.bulk_out, e.bulk_in, e.in_packet, e.interrupt_in), (1, 0x02, 0x82, 512, Some(0x83)));
        assert_eq!(e.protocol, 1);
        assert!(choose(&all, Some(0)).is_err());
        assert!(choose(&all[..1], None).is_err());
        assert!(choose(&[interface(0, 0xFE, &[(0x81, true, 64)])], None).is_err());
    }
}
