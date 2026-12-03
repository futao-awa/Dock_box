//! Core Audio endpoint control. Interfaces stay on the UI apartment and are
//! released when the popup closes; no audio service, polling thread or process.
use crate::platform::ComApartment;
use std::{ffi::c_void, mem, ptr};
use windows_sys::{core::GUID, Win32::System::Com::*};

const ENUMERATOR: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const IID_ENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
const IID_VOLUME: GUID = GUID::from_u128(0x5cdf2c82_841e_4546_9722_0cf74078229a);
struct Interface(*mut c_void);
impl Interface {
    unsafe fn slot(&self, index: usize) -> usize {
        *(*(self.0 as *const *const usize)).add(index)
    }
}
impl Drop for Interface {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    mem::transmute(self.slot(2));
                release(self.0);
            }
        }
    }
}
fn checked(status: i32) -> Result<(), String> {
    if status >= 0 {
        Ok(())
    } else {
        Err(format!("无法访问默认音频输出 (0x{:08X})", status as u32))
    }
}
pub struct Volume {
    endpoint: Interface,
    _apartment: ComApartment,
}
impl Volume {
    pub fn open() -> Result<Self, String> {
        let apartment = ComApartment::new()?;
        unsafe {
            let mut enumerator = Interface(ptr::null_mut());
            checked(CoCreateInstance(
                &ENUMERATOR,
                ptr::null_mut(),
                CLSCTX_ALL,
                &IID_ENUMERATOR,
                &mut enumerator.0,
            ))?;
            // IMMDeviceEnumerator::GetDefaultAudioEndpoint(eRender,eMultimedia).
            let get: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32 =
                mem::transmute(enumerator.slot(4));
            let mut device = Interface(ptr::null_mut());
            checked(get(enumerator.0, 0, 1, &mut device.0))?;
            let activate: unsafe extern "system" fn(
                *mut c_void,
                *const GUID,
                u32,
                *const c_void,
                *mut *mut c_void,
            ) -> i32 = mem::transmute(device.slot(3));
            let mut endpoint = Interface(ptr::null_mut());
            checked(activate(
                device.0,
                &IID_VOLUME,
                CLSCTX_ALL,
                ptr::null(),
                &mut endpoint.0,
            ))?;
            Ok(Self {
                endpoint,
                _apartment: apartment,
            })
        }
    }
    pub fn read(&self) -> Result<(f32, bool), String> {
        unsafe {
            let get: unsafe extern "system" fn(*mut c_void, *mut f32) -> i32 =
                mem::transmute(self.endpoint.slot(9));
            let mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                mem::transmute(self.endpoint.slot(15));
            let mut level = 0.;
            let mut muted = 0;
            checked(get(self.endpoint.0, &mut level))?;
            checked(mute(self.endpoint.0, &mut muted))?;
            Ok((level.clamp(0., 1.) * 100., muted != 0))
        }
    }
    pub fn set(&self, level: f32) -> Result<(), String> {
        unsafe {
            let set: unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> i32 =
                mem::transmute(self.endpoint.slot(7));
            checked(set(
                self.endpoint.0,
                level.clamp(0., 100.) / 100.,
                ptr::null(),
            ))
        }
    }
    pub fn mute(&self, muted: bool) -> Result<(), String> {
        unsafe {
            let set: unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> i32 =
                mem::transmute(self.endpoint.slot(14));
            checked(set(self.endpoint.0, i32::from(muted), ptr::null()))
        }
    }
}
