use std::io;
use std::sync::Arc;
use std::thread;

use mdns_sd::{ServiceDaemon, ServiceEvent};

use super::{Found, Phones};

pub struct Finder {
    phones: Arc<Phones>,
    daemon: ServiceDaemon,
}

impl Finder {
    pub fn start() -> io::Result<Finder> {
        let daemon = ServiceDaemon::new().map_err(io::Error::other)?;
        let events = daemon.browse("_clampcam._tcp.local.").map_err(io::Error::other)?;
        let phones = Arc::<Phones>::default();
        thread::spawn({
            let phones = phones.clone();
            move || {
                for event in events {
                    match event {
                        ServiceEvent::ServiceResolved(s) => {
                            let property = |key: &str| s.get_property_val_str(key).map(str::to_owned);
                            let found = Found::new(property, s.get_addresses().iter().map(|a| a.to_ip_addr()), s.get_port());
                            phones.lock().unwrap().insert(s.get_fullname().to_owned(), found);
                        }
                        ServiceEvent::ServiceRemoved(_, name) => {
                            phones.lock().unwrap().remove(&name);
                        }
                        _ => {}
                    }
                }
            }
        });
        Ok(Finder { phones, daemon })
    }

    pub fn phones(&self) -> &Phones {
        &self.phones
    }
}

impl Drop for Finder {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}
