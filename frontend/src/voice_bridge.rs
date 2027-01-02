use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"])]
    pub fn minimize();

    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"])]
    pub fn toggleMaximize();

    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"])]
    pub fn close();

    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"])]
    pub fn requestAttention();

    #[wasm_bindgen(js_namespace = ["window", "VoicesAudioFX"])]
    pub fn playJoin();

    #[wasm_bindgen(js_namespace = ["window", "VoicesAudioFX"])]
    pub fn playMention();

    #[wasm_bindgen(js_namespace = ["window", "VoicesAudioFX"])]
    pub fn playPoke();

    #[wasm_bindgen(js_namespace = ["window", "VoicesAudioFX"])]
    pub fn playStartup();

    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"])]
    pub fn startDragging();

    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"])]
    pub fn startResize(direction: &str);

    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"])]
    pub fn openExternal(url: &str);

    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"])]
    pub async fn getAutostartEnabled() -> JsValue;

    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"], catch)]
    pub async fn setAutostartEnabled(enabled: bool) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesUI"])]
    pub fn scrollToBottom(el: &web_sys::Element);

    #[wasm_bindgen(js_namespace = ["window", "VoicesUI"])]
    pub fn scrollToBottomIfNear(el: &web_sys::Element);

    #[wasm_bindgen(js_namespace = ["window", "VoicesUI"])]
    pub fn isScrolledUp(el: &web_sys::Element) -> bool;

    #[wasm_bindgen(js_namespace = ["window", "VoicesUI"])]
    pub fn downloadFile(url: &str, file_name: &str);

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn join(
        provider: &str,
        app_id: &str,
        user_id: &str,
        room_name: &str,
        livekit_url: &str,
        token: &str,
        stun_url: &str,
        turn_url: &str,
        turn_user: &str,
        turn_pass: &str,
        on_speaking: &js_sys::Function,
    ) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn leave() -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn setMuted(muted: bool) -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setDeafened(deafened: bool);

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setUserVolume(user_id: &str, volume: f64);

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn getUserVolume(user_id: &str) -> f64;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setMicVolume(volume_pct: f64);

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setMasterVolume(volume_pct: f64);

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setNoiseGate(threshold_pct: f64);

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn listAudioInputs() -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn listAudioOutputs() -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn setInputDevice(device_id: &str) -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn setOutputDevice(device_id: &str) -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn getAudioPrefs() -> String;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setAudioPrefs(
        ptt_enabled: bool,
        ptt_key: &str,
        noise_suppression: bool,
        input_device_id: &str,
        output_device_id: &str,
        audio_quality: &str,
        mic_volume: f64,
        master_volume: f64,
        noise_gate_threshold: f64,
    );

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setPttListener(enabled: bool, key_code: &str, on_mute_change: &js_sys::Function);

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setConnectionQualityListener(on_quality: &js_sys::Function);

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setDisconnectListener(on_disconnect: &js_sys::Function);

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn startMicTest(on_level: &js_sys::Function) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn stopMicTest();

    // Separate Screen Share bridge (720p / 30 FPS, Video-Only Agora account)
    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = listSources, catch)]
    pub async fn screenListSources() -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = startNativeShare, catch)]
    pub async fn screenStartNativeShare(
        app_id: &str,
        channel_name: &str,
        user_id: &str,
        token: &str,
        source_id: &str,
        mode: &str,
        share_audio: bool,
        on_remote_change: &js_sys::Function,
        on_local_stopped: &js_sys::Function,
    ) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = connectViewer, catch)]
    pub async fn screenConnectViewer(
        app_id: &str,
        channel_name: &str,
        user_id: &str,
        token: &str,
        target_user_id: &str,
        on_remote_change: &js_sys::Function,
    ) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = startShare, catch)]
    pub async fn screenStartShare(
        app_id: &str,
        channel_name: &str,
        user_id: &str,
        token: &str,
        mode: &str,
        on_remote_change: &js_sys::Function,
        on_local_stopped: &js_sys::Function,
    ) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = stopShare, catch)]
    pub async fn screenStopShare() -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = stopWatching)]
    pub fn screenStopWatching();

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = setStreamVolume)]
    pub fn screenSetStreamVolume(volume_pct: f64);

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = getStreamVolume)]
    pub fn screenGetStreamVolume() -> f64;

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = playRemoteVideo)]
    pub fn screenPlayRemoteVideo(uid: &str, container_id: &str) -> bool;

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = playLocalPreview)]
    pub fn screenPlayLocalPreview(container_id: &str) -> bool;

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = playHoverPreview)]
    pub fn screenPlayHoverPreview(uid: &str, is_self: bool, container_id: &str) -> bool;

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = hasRemoteVideo)]
    pub fn screenHasRemoteVideo(uid: &str) -> bool;

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = toggleFullscreen)]
    pub fn screenToggleFullscreen(container_id: &str);

    #[wasm_bindgen(js_namespace = ["window", "VoicesScreenShare"], js_name = leave, catch)]
    pub async fn screenLeave() -> Result<(), JsValue>;

    // In-game Voice Overlay bridge
    #[wasm_bindgen(js_namespace = ["window", "VoicesOverlay"], js_name = update)]
    pub fn overlayUpdate(active: bool, participants_json: &str);

    #[wasm_bindgen(js_namespace = ["window", "VoicesOverlay"], js_name = listen)]
    pub fn overlayListen(on_update: &js_sys::Function);

    #[wasm_bindgen(js_namespace = ["window", "VoicesOverlay"], js_name = getInitial, catch)]
    pub async fn overlayGetInitial() -> Result<JsValue, JsValue>;
}
