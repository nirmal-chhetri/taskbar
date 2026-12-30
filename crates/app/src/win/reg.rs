use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, KEY_READ, KEY_SET_VALUE,
    REG_VALUE_TYPE,
};

use super::wide;

pub struct Key(HKEY);

impl Key {
    pub fn open(root: HKEY, sub: &str) -> Option<Key> {
        let wsub = wide(sub);
        let mut h = HKEY::default();
        let r = unsafe { RegOpenKeyExW(root, PCWSTR(wsub.as_ptr()), 0, KEY_READ, &mut h) };
        if r.is_ok() {
            Some(Key(h))
        } else {
            None
        }
    }

    pub fn open_rw(root: HKEY, sub: &str) -> Option<Key> {
        let wsub = wide(sub);
        let mut h = HKEY::default();
        let r = unsafe {
            RegOpenKeyExW(root, PCWSTR(wsub.as_ptr()), 0, KEY_READ | KEY_SET_VALUE, &mut h)
        };
        if r.is_ok() {
            Some(Key(h))
        } else {
            None
        }
    }

    pub fn get_bytes(&self, name: &str) -> Option<Vec<u8>> {
        let wname = wide(name);
        unsafe {
            let mut ty = REG_VALUE_TYPE::default();
            let mut cb: u32 = 0;
            if RegQueryValueExW(self.0, PCWSTR(wname.as_ptr()), None, Some(&mut ty), None, Some(&mut cb)).0 != 0 || cb == 0 {
                return None;
            }
            let mut buf = vec![0u8; cb as usize];
            if RegQueryValueExW(
                self.0,
                PCWSTR(wname.as_ptr()),
                None,
                Some(&mut ty),
                Some(buf.as_mut_ptr()),
                Some(&mut cb),
            )
            .0 != 0
            {
                return None;
            }
            buf.truncate(cb as usize);
            Some(buf)
        }
    }

    pub fn set_bytes(&self, name: &str, ty: REG_VALUE_TYPE, data: &[u8]) -> bool {
        let wname = wide(name);
        unsafe { RegSetValueExW(self.0, PCWSTR(wname.as_ptr()), 0, ty, Some(data)).0 == 0 }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
