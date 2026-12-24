#[cfg(windows)]
mod imp {
    use windows::core::Interface;
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::Media::Audio::{
        eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    struct ComGuard(bool);

    impl ComGuard {
        fn init() -> Result<Self, String> {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr.is_ok() {
                Ok(Self(true))
            } else if hr == RPC_E_CHANGED_MODE {
                Ok(Self(false))
            } else {
                Err(format!("COM init failed: {hr:?}"))
            }
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    /// Adjusts the Windows per-application WASAPI volume & mute state for `target_pid` (scrcpy.exe).
    /// Returns `Ok(true)` if a matching audio session was found and updated, `Ok(false)` if the
    /// process has not created a WASAPI audio session yet.
    pub fn set_process_volume(
        target_pid: u32,
        volume_percent: u8,
        muted: bool,
    ) -> Result<bool, String> {
        if target_pid == 0 {
            return Ok(false);
        }

        let _com = ComGuard::init()?;
        let level = (volume_percent.min(100) as f32) / 100.0;

        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("Failed to create MMDeviceEnumerator: {e}"))?;

            let endpoints = enumerator
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                .map_err(|e| format!("Failed to enumerate active audio endpoints: {e}"))?;

            let dev_count = endpoints
                .GetCount()
                .map_err(|e| format!("Failed to get audio endpoint count: {e}"))?;

            let mut matched = false;
            for d in 0..dev_count {
                let Ok(device) = endpoints.Item(d) else {
                    continue;
                };
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(session_enum) = manager.GetSessionEnumerator() else {
                    continue;
                };
                let Ok(count) = session_enum.GetCount() else {
                    continue;
                };

                for i in 0..count {
                    let Ok(control) = session_enum.GetSession(i) else {
                        continue;
                    };
                    let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                        continue;
                    };
                    let Ok(pid) = control2.GetProcessId() else {
                        continue;
                    };
                    if pid == target_pid {
                        if let Ok(simple_vol) = control.cast::<ISimpleAudioVolume>() {
                            let _ = simple_vol.SetMasterVolume(level, std::ptr::null());
                            let _ = simple_vol.SetMute(muted, std::ptr::null());
                            matched = true;
                        }
                    }
                }
            }

            Ok(matched)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set_process_volume(
        _target_pid: u32,
        _volume_percent: u8,
        _muted: bool,
    ) -> Result<bool, String> {
        Ok(false)
    }
}

pub use imp::set_process_volume;
