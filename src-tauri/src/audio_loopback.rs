use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tauri::ipc::{Channel, InvokeResponseBody};

static AUDIO_RUNNING: AtomicBool = AtomicBool::new(false);
static AUDIO_GEN: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub fn stop_audio_loopback() {
    AUDIO_GEN.fetch_add(1, Ordering::SeqCst);
    AUDIO_RUNNING.store(false, Ordering::SeqCst);
}

#[tauri::command]
pub fn start_audio_loopback(
    source_id: String,
    on_audio: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let my_gen = AUDIO_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        AUDIO_RUNNING.store(true, Ordering::SeqCst);

        let (kind, raw_id) = source_id
            .split_once(':')
            .ok_or_else(|| "Geçersiz ekran kaynağı".to_string())?;
        let target_id: u32 = raw_id
            .parse()
            .map_err(|_| "Geçersiz kaynak kimliği".to_string())?;

        // Resolve target PID and loopback mode:
        // - For a specific window: include ONLY that window's process tree (no echo from Voices/other apps).
        // - For a full monitor: exclude Voices' own process tree so friends' voices never echo into the stream.
        let (target_pid, include_tree) = if kind == "window" {
            let pid = xcap::Window::all()
                .ok()
                .and_then(|list| list.into_iter().find(|w| w.id().ok() == Some(target_id)))
                .and_then(|w| w.pid().ok())
                .ok_or_else(|| "Pencere süreci bulunamadı".to_string())?;
            (pid, true)
        } else {
            (std::process::id(), false)
        };

        std::thread::spawn(move || {
            if let Err(e) = run_process_loopback(target_pid, include_tree, my_gen, on_audio) {
                eprintln!("[voices-audio-loopback] error: {e}");
            }
            if AUDIO_GEN.load(Ordering::SeqCst) == my_gen {
                AUDIO_RUNNING.store(false, Ordering::SeqCst);
            }
        });
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (source_id, on_audio);
        Err("Uygulama sesi yakalama yalnızca Windows'ta desteklenir".into())
    }
}

#[cfg(target_os = "windows")]
fn run_process_loopback(
    target_pid: u32,
    include_tree: bool,
    my_gen: u64,
    on_audio: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    use std::mem::ManuallyDrop;
    use windows::core::{implement, Interface, HRESULT};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::Media::Audio::{
        ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
        IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
        IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
        AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
        PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        WAVEFORMATEX,
    };
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, BLOB, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
    use windows::Win32::System::Variant::VT_BLOB;

    #[implement(IActivateAudioInterfaceCompletionHandler)]
    struct CompletionHandler {
        event: HANDLE,
    }

    impl IActivateAudioInterfaceCompletionHandler_Impl for CompletionHandler_Impl {
        fn ActivateCompleted(
            &self,
            _activateoperation: windows::core::Ref<'_, IActivateAudioInterfaceAsyncOperation>,
        ) -> windows::core::Result<()> {
            unsafe {
                let _ = SetEvent(self.event);
            }
            Ok(())
        }
    }

    unsafe {
        let co_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_co_init = co_hr.is_ok();

        let result = (|| -> Result<(), String> {
            let activate_event = CreateEventW(None, false, false, None)
                .map_err(|e| format!("CreateEventW failed: {e}"))?;

            let loopback_mode = if include_tree {
                PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE
            } else {
                PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE
            };

            let mut activation_params = AUDIOCLIENT_ACTIVATION_PARAMS {
                ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                    ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                        TargetProcessId: target_pid,
                        ProcessLoopbackMode: loopback_mode,
                    },
                },
            };

            let prop = ManuallyDrop::new(PROPVARIANT {
                Anonymous: PROPVARIANT_0 {
                    Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                        vt: VT_BLOB,
                        wReserved1: 0,
                        wReserved2: 0,
                        wReserved3: 0,
                        Anonymous: PROPVARIANT_0_0_0 {
                            blob: BLOB {
                                cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                                pBlobData: &mut activation_params as *mut _ as *mut u8,
                            },
                        },
                    }),
                },
            });

            let handler: IActivateAudioInterfaceCompletionHandler =
                CompletionHandler { event: activate_event }.into();

            let operation = ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(&*prop),
                &handler,
            )
            .map_err(|e| {
                let _ = CloseHandle(activate_event);
                format!("ActivateAudioInterfaceAsync failed: {e}")
            })?;

            let wait = WaitForSingleObject(activate_event, 5000);
            let _ = CloseHandle(activate_event);
            if wait != WAIT_OBJECT_0 {
                return Err("ActivateAudioInterfaceAsync timed out".into());
            }

            let mut activate_hr = HRESULT(0);
            let mut unk = None;
            operation
                .GetActivateResult(&mut activate_hr, &mut unk)
                .map_err(|e| format!("GetActivateResult failed: {e}"))?;
            if activate_hr.is_err() {
                return Err(format!("Audio activation HR error: {activate_hr:?}"));
            }
            let audio_client: IAudioClient = unk
                .ok_or_else(|| "No audio client returned".to_string())?
                .cast()
                .map_err(|e| format!("Cast to IAudioClient failed: {e}"))?;

            // 48 kHz, 2 channels, 32-bit IEEE float (WAVE_FORMAT_IEEE_FLOAT = 3)
            let wfx = WAVEFORMATEX {
                wFormatTag: 3,
                nChannels: 2,
                nSamplesPerSec: 48000,
                nAvgBytesPerSec: 48000 * 2 * 4,
                nBlockAlign: 8,
                wBitsPerSample: 32,
                cbSize: 0,
            };

            audio_client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    200_000, // 20 ms
                    0,
                    &wfx,
                    None,
                )
                .map_err(|e| format!("IAudioClient::Initialize failed: {e}"))?;

            let sample_event = CreateEventW(None, false, false, None)
                .map_err(|e| format!("CreateEventW sample failed: {e}"))?;
            if let Err(e) = audio_client.SetEventHandle(sample_event) {
                let _ = CloseHandle(sample_event);
                return Err(format!("SetEventHandle failed: {e}"));
            }

            let capture_client: IAudioCaptureClient = match audio_client.GetService() {
                Ok(c) => c,
                Err(e) => {
                    let _ = CloseHandle(sample_event);
                    return Err(format!("GetService<IAudioCaptureClient> failed: {e}"));
                }
            };

            if let Err(e) = audio_client.Start() {
                let _ = CloseHandle(sample_event);
                return Err(format!("IAudioClient::Start failed: {e}"));
            }

            let mut silence_buf: Vec<u8> = Vec::new();
            while AUDIO_RUNNING.load(Ordering::SeqCst)
                && AUDIO_GEN.load(Ordering::SeqCst) == my_gen
            {
                let _ = WaitForSingleObject(sample_event, 100);
                if !AUDIO_RUNNING.load(Ordering::SeqCst)
                    || AUDIO_GEN.load(Ordering::SeqCst) != my_gen
                {
                    break;
                }

                loop {
                    let packet_len = match capture_client.GetNextPacketSize() {
                        Ok(n) => n,
                        Err(_) => break,
                    };
                    if packet_len == 0 {
                        break;
                    }
                    let mut data_ptr: *mut u8 = std::ptr::null_mut();
                    let mut num_frames: u32 = 0;
                    let mut flags: u32 = 0;
                    if capture_client
                        .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                        .is_err()
                    {
                        break;
                    }

                    let byte_len = (num_frames as usize) * 8;
                    if byte_len > 0 {
                        let send_res = if (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0
                            || data_ptr.is_null()
                        {
                            silence_buf.resize(byte_len, 0);
                            silence_buf.fill(0);
                            on_audio.send(InvokeResponseBody::Raw(silence_buf[..byte_len].to_vec()))
                        } else {
                            let slice = std::slice::from_raw_parts(data_ptr, byte_len);
                            on_audio.send(InvokeResponseBody::Raw(slice.to_vec()))
                        };
                        let _ = capture_client.ReleaseBuffer(num_frames);
                        if send_res.is_err() {
                            AUDIO_RUNNING.store(false, Ordering::SeqCst);
                            break;
                        }
                    } else {
                        let _ = capture_client.ReleaseBuffer(num_frames);
                    }
                }
            }

            let _ = audio_client.Stop();
            let _ = CloseHandle(sample_event);
            Ok(())
        })();

        if did_co_init {
            CoUninitialize();
        }
        result
    }
}
