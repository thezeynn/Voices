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

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn startMicTest(on_level: &js_sys::Function) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn stopMicTest();
}
