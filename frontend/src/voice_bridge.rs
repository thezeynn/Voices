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
    pub fn startDragging();

    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"])]
    pub fn startResize(direction: &str);

    #[wasm_bindgen(js_namespace = ["window", "VoicesWindow"])]
    pub fn openExternal(url: &str);

    #[wasm_bindgen(js_namespace = ["window", "VoicesUI"])]
    pub fn scrollToBottom(el: &web_sys::Element);

    #[wasm_bindgen(js_namespace = ["window", "VoicesUI"])]
    pub fn downloadFile(url: &str, file_name: &str);

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn join(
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

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn listAudioInputs() -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"], catch)]
    pub async fn setInputDevice(device_id: &str) -> Result<(), JsValue>;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn getAudioPrefs() -> String;

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setAudioPrefs(
        ptt_enabled: bool,
        ptt_key: &str,
        noise_suppression: bool,
        input_device_id: &str,
    );

    #[wasm_bindgen(js_namespace = ["window", "VoicesVoice"])]
    pub fn setPttListener(enabled: bool, key_code: &str, on_mute_change: &js_sys::Function);
}
