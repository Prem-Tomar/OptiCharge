// SPDX-License-Identifier: GPL-3.0-only
//! Only call the two ASUS battery methods on one active local WMI instance.
use crate::Result;
use windows::{
    core::{w, BSTR, PCWSTR},
    Win32::System::{Com::*, Variant::VARIANT, Wmi::*},
};

pub struct Controller {
    svc: IWbemServices,
    class: IWbemClassObject,
    path: BSTR,
}
impl Controller {
    pub fn open() -> Result<Self> {
        // SAFETY: COM is initialized on this thread in platform::entry. Owned COM
        // wrappers release the objects and VARIANTs when the operation finishes.
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let empty = BSTR::new();
            let svc = locator.ConnectServer(
                &BSTR::from(r"ROOT\WMI"),
                &empty,
                &empty,
                &empty,
                0,
                &empty,
                None,
            )?;
            CoSetProxyBlanket(
                &svc,
                10,
                0,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            let found = svc.ExecQuery(
                &"WQL".into(),
                &"SELECT * FROM AsusAtkWmi_WMNB WHERE Active = TRUE".into(),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_ENSURE_LOCATABLE,
                None,
            )?;
            let mut objects = [None, None];
            let mut count = 0;
            found.Next(5000, &mut objects, &mut count).ok()?;
            if count != 1 {
                return Err("Expected one active ASUS interface.".into());
            }
            let mut path = VARIANT::default();
            objects[0].as_ref().ok_or("No WMI object.")?.Get(
                w!("__RELPATH"),
                0,
                &mut path,
                None,
                None,
            )?;
            let mut class = None;
            svc.GetObject(
                &"AsusAtkWmi_WMNB".into(),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                Some(&mut class),
                None,
            )?;
            let ctl = Self {
                svc,
                class: class.ok_or("No ASUS driver class.")?,
                path: BSTR::try_from(&path)?,
            };
            let caps = ctl.call(None)?;
            if caps == u32::MAX || caps & 0x10000 == 0 {
                return Err(format!("Unsupported threshold flags {caps:#x}.").into());
            }
            Ok(ctl)
        }
    }
    fn call(&self, target: Option<i64>) -> Result<u32> {
        let (name, method, output) = if target.is_some() {
            ("DEVS", w!("DEVS"), w!("result"))
        } else {
            ("DSTS", w!("DSTS"), w!("device_status"))
        };
        // SAFETY: input names, types and method identifiers come from the ASUS WMI
        // class. All returned interfaces are checked before dereferencing.
        unsafe {
            let mut input = None;
            self.class
                .GetMethod(method, 0, &mut input, std::ptr::null_mut())?;
            let args = input
                .ok_or("Missing ASUS method parameters.")?
                .SpawnInstance(0)?;
            args.Put(w!("Device_ID"), 0, &VARIANT::from(0x00120057_i32), 0)?;
            if let Some(n) = target {
                if !(40..=100).contains(&n) {
                    return Err("Limit outside 40–100%.".into());
                }
                args.Put(w!("Control_status"), 0, &VARIANT::from(n as i32), 0)?;
            }
            let mut result = None;
            self.svc.ExecMethod(
                &self.path,
                &name.into(),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                &args,
                Some(&mut result),
                None,
            )?;
            let mut value = VARIANT::default();
            result
                .ok_or("No ASUS driver response.")?
                .Get(output, 0, &mut value, None, None)?;
            Ok(u32::try_from(&value)?)
        }
    }
    pub fn set(&self, n: i64) -> Result<()> {
        if self.call(Some(n))? != 1 {
            return Err("ASUS did not accept that charge limit.".into());
        }
        Ok(())
    }
}
