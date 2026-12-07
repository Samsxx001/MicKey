use windows::{
    Win32::{
        Media::Audio::{
            Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
            eConsole,
        },
        System::Com::{CLSCTX_ALL, CoCreateInstance},
    },
    core::Result,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Default,
    All,
    Device(String),
}
pub struct Device {
    pub id: String,
    pub name: String,
}
fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn active_devices() -> Result<Vec<IMMDevice>> {
    unsafe {
        let collection = enumerator()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        (0..collection.GetCount()?)
            .map(|i| collection.Item(i))
            .collect()
    }
}
pub fn devices() -> Result<Vec<Device>> {
    use windows::Win32::System::Com::{
        CoTaskMemFree, STGM_READ,
        StructuredStorage::{PropVariantClear, PropVariantToStringAlloc},
    };
    unsafe {
        active_devices()?
            .into_iter()
            .map(|device| {
                let raw = device.GetId()?;
                let id = raw.to_string();
                CoTaskMemFree(Some(raw.0.cast()));
                let id = id?;
                let name = (|| -> Result<String> {
                    let key = PROPERTYKEY {
                        fmtid: windows::core::GUID::from_u128(
                            0xa45c254e_df1c_4efd_8020_67d146a850e0,
                        ),
                        pid: 14,
                    };
                    let mut value = device.OpenPropertyStore(STGM_READ)?.GetValue(&key)?;
                    let raw = PropVariantToStringAlloc(&value);
                    let _ = PropVariantClear(&mut value);
                    let raw = raw?;
                    let text = raw.to_string();
                    CoTaskMemFree(Some(raw.0.cast()));
                    Ok(text?)
                })()
                .unwrap_or_else(|_| id.clone());
                Ok(Device { id, name })
            })
            .collect()
    }
}
fn endpoints(target: &Target) -> Result<Vec<IAudioEndpointVolume>> {
    unsafe {
        let devices = match target {
            Target::Default => vec![enumerator()?.GetDefaultAudioEndpoint(eCapture, eConsole)?],
            Target::All => active_devices()?,
            Target::Device(id) => {
                let id: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
                let device = enumerator()?.GetDevice(PCWSTR(id.as_ptr()))?;
                if device.GetState()? != DEVICE_STATE_ACTIVE {
                    return Err(windows::core::Error::new(
                        windows::Win32::Foundation::E_FAIL,
                        "Selected microphone is disconnected",
                    ));
                }
                vec![device]
            }
        };
        if devices.is_empty() {
            return Err(windows::core::Error::new(
                windows::Win32::Foundation::E_FAIL,
                "No active microphones",
            ));
        }
        devices
            .iter()
            .map(|d| d.Activate(CLSCTX_ALL, None))
            .collect()
    }
}
fn all_muted(states: &[bool]) -> bool {
    !states.is_empty() && states.iter().all(|s| *s)
}
pub fn muted(target: &Target) -> Result<bool> {
    unsafe {
        let states: Result<Vec<bool>> = endpoints(target)?
            .iter()
            .map(|v| Ok(v.GetMute()?.as_bool()))
            .collect();
        Ok(all_muted(&states?))
    }
}
pub fn toggle(target: &Target) -> Result<bool> {
    unsafe {
        let volumes = endpoints(target)?;
        let states: Result<Vec<bool>> =
            volumes.iter().map(|v| Ok(v.GetMute()?.as_bool())).collect();
        let next = !all_muted(&states?);
        let mut failure = None;
        for volume in volumes {
            if let Err(error) = volume.SetMute(next, std::ptr::null()) {
                failure = Some(error);
            }
        }
        if let Some(error) = failure {
            return Err(error);
        }
        Ok(next)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_state_mutes_all_on_next_press() {
        assert!(!all_muted(&[true, false]));
        assert!(!all_muted(&[false, false]));
        assert!(all_muted(&[true, true]));
        assert!(!all_muted(&[]));
    }
}

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM},
        Media::Audio::{
            Endpoints::{IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl},
            *,
        },
        UI::WindowsAndMessaging::{PostMessageW, WM_APP},
    },
    core::{PCWSTR, implement},
};
pub const VOLUME_CHANGED: u32 = WM_APP + 5;
pub const DEVICE_CHANGED: u32 = WM_APP + 6;

fn post(hwnd: usize, message: u32) {
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut _)), message, WPARAM(0), LPARAM(0));
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeListener {
    hwnd: usize,
}
impl IAudioEndpointVolumeCallback_Impl for VolumeListener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        post(self.hwnd, VOLUME_CHANGED);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceListener {
    hwnd: usize,
}
impl IMMNotificationClient_Impl for DeviceListener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        post(self.hwnd, DEVICE_CHANGED);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        post(self.hwnd, DEVICE_CHANGED);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        post(self.hwnd, DEVICE_CHANGED);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eCapture && role == eConsole {
            post(self.hwnd, DEVICE_CHANGED);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

// Only event callbacks run while idle: no timer or polling thread is needed.
pub struct Monitor {
    enumerator: IMMDeviceEnumerator,
    devices: IMMNotificationClient,
    listener: IAudioEndpointVolumeCallback,
    volumes: Vec<IAudioEndpointVolume>,
}
impl Monitor {
    pub fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices: IMMNotificationClient = DeviceListener {
                hwnd: hwnd.0 as usize,
            }
            .into();
            let listener: IAudioEndpointVolumeCallback = VolumeListener {
                hwnd: hwnd.0 as usize,
            }
            .into();
            enumerator.RegisterEndpointNotificationCallback(&devices)?;
            let mut monitor = Self {
                enumerator,
                devices,
                listener,
                volumes: Vec::new(),
            };
            // A missing mic is a normal state; the device listener can detect reconnection.
            let _ = monitor.rebind(&Target::Default);
            Ok(monitor)
        }
    }
    pub fn rebind(&mut self, target: &Target) -> Result<()> {
        unsafe {
            for volume in self.volumes.drain(..) {
                let _ = volume.UnregisterControlChangeNotify(&self.listener);
            }
            for volume in endpoints(target)? {
                volume.RegisterControlChangeNotify(&self.listener)?;
                self.volumes.push(volume);
            }
            Ok(())
        }
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        unsafe {
            for volume in self.volumes.drain(..) {
                let _ = volume.UnregisterControlChangeNotify(&self.listener);
            }
            let _ = self
                .enumerator
                .UnregisterEndpointNotificationCallback(&self.devices);
        }
    }
}
