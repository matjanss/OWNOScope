//! The few things the drivers need from USB: listing what is plugged in, hearing when
//! that changes, and writing to and reading from the two bulk endpoints of a device's
//! first interface.
//!
//! Linux, macOS and Windows use `nusb` (pure Rust, nothing extra to install). `nusb`
//! has no FreeBSD support, so FreeBSD goes through the system's libusb (`rusb`). The
//! `libusb` feature selects that on the other systems too, to try it without FreeBSD.

pub mod tmc;

#[cfg(any(target_os = "freebsd", feature = "libusb"))]
pub use libusb::{Found, Link, changes, find, list};
#[cfg(not(any(target_os = "freebsd", feature = "libusb")))]
pub use native::{Found, Link, changes, find, list};

fn describe(out_address: u8, in_address: u8, in_packet: usize) -> String {
    format!("endpoints out {out_address:#04x} in {in_address:#04x}, {in_packet}-byte packets")
}

/// The first OUT and the first IN endpoint among these addresses.
fn endpoint_pair(addresses: impl Iterator<Item = u8>) -> Result<(u8, u8), String> {
    let (mut ep_out, mut ep_in) = (None, None);
    for address in addresses {
        if address & 0x80 != 0 {
            ep_in.get_or_insert(address);
        } else {
            ep_out.get_or_insert(address);
        }
    }
    Ok((ep_out.ok_or("the scope has no OUT endpoint")?, ep_in.ok_or("the scope has no IN endpoint")?))
}

#[cfg(not(any(target_os = "freebsd", feature = "libusb")))]
mod native {
    use std::time::Duration;

    use nusb::MaybeFuture;
    use nusb::transfer::{Buffer, Bulk, In, Out};

    /// A device that is plugged in but not opened.
    pub type Found = nusb::DeviceInfo;

    pub fn find(vid: u16, pid: u16) -> Option<Found> {
        nusb::list_devices().wait().ok()?.find(|d| d.vendor_id() == vid && d.product_id() == pid)
    }

    /// Every device plugged in.
    pub fn list() -> Vec<crate::driver::UsbDevice> {
        let Ok(devices) = nusb::list_devices().wait() else { return Vec::new() };
        devices
            .map(|d| crate::driver::UsbDevice {
                vendor: d.vendor_id(),
                product: d.product_id(),
                serial: d.serial_number().map(str::to_string),
                found: Some(d),
            })
            .collect()
    }

    /// A count that moves on whenever a device is plugged in or out; `None` where the
    /// system does not tell, so the caller looks again from time to time. The first
    /// call starts listening, in a thread of its own that stays for the program's life.
    pub fn changes() -> Option<u64> {
        use std::sync::OnceLock;
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNT: AtomicU64 = AtomicU64::new(0);
        static WATCHING: OnceLock<bool> = OnceLock::new();
        let watching = *WATCHING.get_or_init(|| {
            let Ok(mut watch) = nusb::watch_devices() else { return false };
            std::thread::Builder::new()
                .name("usb-plug".into())
                .spawn(move || {
                    while super::wait_next(&mut watch).is_some() {
                        COUNT.fetch_add(1, Ordering::Relaxed);
                    }
                })
                .is_ok()
        });
        watching.then(|| COUNT.load(Ordering::Relaxed))
    }

    /// An opened device with its interface claimed.
    pub struct Link {
        out_ep: nusb::Endpoint<Bulk, Out>,
        in_ep: nusb::Endpoint<Bulk, In>,
        pub out_address: u8,
        pub in_address: u8,
        /// Largest packet of the IN endpoint; reads ask for a multiple of it.
        pub in_packet: usize,
    }

    impl Link {
        pub fn open(found: Found) -> Result<Self, String> {
            let dev = found.open().wait().map_err(|e| format!("could not open the scope: {e}"))?;
            // Newer Linux kernels bind a serial driver to it: detach that first.
            let intf = dev
                .detach_and_claim_interface(0)
                .wait()
                .or_else(|_| dev.claim_interface(0).wait())
                .map_err(|e| format!("could not claim the scope's USB interface: {e}"))?;
            let addresses = intf.descriptor().into_iter().flat_map(|d| d.endpoints().map(|ep| ep.address()));
            let (out_address, in_address) = super::endpoint_pair(addresses)?;
            let out_ep = intf
                .endpoint::<Bulk, Out>(out_address)
                .map_err(|e| format!("bulk OUT endpoint {out_address:#04x}: {e}"))?;
            let in_ep = intf
                .endpoint::<Bulk, In>(in_address)
                .map_err(|e| format!("bulk IN endpoint {in_address:#04x}: {e}"))?;
            let in_packet = in_ep.max_packet_size().max(1);
            Ok(Link { out_ep, in_ep, out_address, in_address, in_packet })
        }
    }

    impl crate::link::Link for Link {
        fn in_packet(&self) -> usize {
            self.in_packet
        }

        fn describe(&self) -> String {
            super::describe(self.out_address, self.in_address, self.in_packet)
        }

        fn write(&mut self, data: &[u8], timeout: Duration) -> Result<(), String> {
            let mut buf = Buffer::new(data.len());
            buf.extend_from_slice(data);
            self.out_ep.transfer_blocking(buf, timeout).status.map_err(|e| format!("USB write failed: {e}"))
        }

        fn read(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>, String> {
            let c = self.in_ep.transfer_blocking(Buffer::new(len), timeout);
            c.status.map_err(|e| format!("USB read failed: {e}"))?;
            let mut v = c.buffer.into_vec();
            v.truncate(c.actual_len);
            Ok(v)
        }
    }
}

#[cfg(any(target_os = "freebsd", feature = "libusb"))]
mod libusb {
    use std::time::Duration;

    use rusb::{DeviceHandle, GlobalContext, TransferType};

    /// A device that is plugged in but not opened.
    pub type Found = rusb::Device<GlobalContext>;

    pub fn find(vid: u16, pid: u16) -> Option<Found> {
        rusb::devices()
            .ok()?
            .iter()
            .find(|d| d.device_descriptor().is_ok_and(|x| x.vendor_id() == vid && x.product_id() == pid))
    }

    /// Every device plugged in. The serial number is left out: reading it means
    /// opening the device, which FreeBSD allows only root.
    pub fn list() -> Vec<crate::driver::UsbDevice> {
        let Ok(devices) = rusb::devices() else { return Vec::new() };
        devices
            .iter()
            .filter_map(|d| {
                let x = d.device_descriptor().ok()?;
                Some(crate::driver::UsbDevice {
                    vendor: x.vendor_id(),
                    product: x.product_id(),
                    serial: None,
                    found: Some(d),
                })
            })
            .collect()
    }

    /// Plug-in events are not listened for here: the caller looks again from time to time.
    pub fn changes() -> Option<u64> {
        None
    }

    /// An opened device with its interface claimed; closing the handle releases it.
    pub struct Link {
        handle: DeviceHandle<GlobalContext>,
        pub out_address: u8,
        pub in_address: u8,
        /// Largest packet of the IN endpoint; reads ask for a multiple of it.
        pub in_packet: usize,
    }

    impl Link {
        pub fn open(found: Found) -> Result<Self, String> {
            let handle = found.open().map_err(|e| format!("could not open the scope: {e}"))?;
            // Linux binds a serial driver to the scope, which has to be detached. Only
            // asked for when a plain claim fails: FreeBSD refuses a claim that may
            // detach to all but root, even with no driver there.
            handle
                .claim_interface(0)
                .or_else(|_| {
                    let _ = handle.set_auto_detach_kernel_driver(true);
                    handle.claim_interface(0)
                })
                .map_err(|e| format!("could not claim the scope's USB interface: {e}"))?;
            let config =
                found.active_config_descriptor().map_err(|e| format!("could not read the scope's USB setup: {e}"))?;
            let endpoints: Vec<(u8, u16)> = config
                .interfaces()
                .filter(|i| i.number() == 0)
                .flat_map(|i| i.descriptors().take(1))
                .flat_map(|d| {
                    d.endpoint_descriptors()
                        .filter(|e| e.transfer_type() == TransferType::Bulk)
                        .map(|e| (e.address(), e.max_packet_size()))
                        .collect::<Vec<_>>()
                })
                .collect();
            let (out_address, in_address) = super::endpoint_pair(endpoints.iter().map(|&(a, _)| a))?;
            let in_packet = endpoints.iter().find(|e| e.0 == in_address).map_or(1, |e| usize::from(e.1).max(1));
            Ok(Link { handle, out_address, in_address, in_packet })
        }
    }

    impl crate::link::Link for Link {
        fn in_packet(&self) -> usize {
            self.in_packet
        }

        fn describe(&self) -> String {
            super::describe(self.out_address, self.in_address, self.in_packet)
        }

        fn write(&mut self, data: &[u8], timeout: Duration) -> Result<(), String> {
            let sent = self
                .handle
                .write_bulk(self.out_address, data, at_least_1ms(timeout))
                .map_err(|e| format!("USB write failed: {e}"))?;
            if sent != data.len() {
                return Err(format!("USB write failed: only {sent} of {} bytes sent", data.len()));
            }
            Ok(())
        }

        fn read(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>, String> {
            let mut v = vec![0; len];
            let n = self
                .handle
                .read_bulk(self.in_address, &mut v, at_least_1ms(timeout))
                .map_err(|e| format!("USB read failed: {e}"))?;
            v.truncate(n);
            Ok(v)
        }
    }

    /// libusb waits for ever when the timeout is zero.
    fn at_least_1ms(timeout: Duration) -> Duration {
        timeout.max(Duration::from_millis(1))
    }
}

/// The next item of a stream, waiting for it on this thread.
#[cfg(not(any(target_os = "freebsd", feature = "libusb")))]
fn wait_next<S: futures_core::Stream + Unpin>(stream: &mut S) -> Option<S::Item> {
    use std::pin::Pin;
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};

    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        match Pin::new(&mut *stream).poll_next(&mut cx) {
            Poll::Ready(item) => return item,
            Poll::Pending => std::thread::park(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_first_endpoint_of_each_direction() {
        assert_eq!(endpoint_pair([0x81, 0x03, 0x82, 0x04].into_iter()), Ok((0x03, 0x81)));
        assert!(endpoint_pair([0x81].into_iter()).is_err());
        assert!(endpoint_pair([0x03].into_iter()).is_err());
    }
}
