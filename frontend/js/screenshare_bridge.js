// Separate Agora Screen Share module for Voices (720p / 30 FPS, Video-Only)
window.VoicesScreenShare = (function () {
    let client = null;
    let joinedChannel = null;
    let joinedAppId = null;
    let localTrack = null;
    const remoteTracks = new Map();
    let remoteChangeCb = null;
    let localStoppedCb = null;
    let connectPromise = null;
    let nativeCanvas = null;
    let nativeStream = null;

    function tauriInvoke(cmd, args) {
        if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
            return window.__TAURI__.core.invoke(cmd, args);
        }
        if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === "function") {
            return window.__TAURI_INTERNALS__.invoke(cmd, args);
        }
        return Promise.reject(new Error("Tauri API kullanılamıyor"));
    }

    function createTauriChannel(onMessage) {
        if (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.Channel) {
            const ch = new window.__TAURI__.core.Channel();
            ch.onmessage = onMessage;
            return ch;
        }
        if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.transformCallback === "function") {
            const id = window.__TAURI_INTERNALS__.transformCallback((msg) => {
                if (typeof onMessage === "function") onMessage(msg);
            });
            return {
                __TAURI_CHANNEL_MARKER__: true,
                id,
                toJSON: () => `__CHANNEL__:${id}`,
            };
        }
        throw new Error("Tauri Channel kullanılamıyor");
    }

    function clearEl(id) {
        const el = document.getElementById(id);
        if (el) el.innerHTML = "";
        return el;
    }

    function ensureClient() {
        const AgoraRTC = window.AgoraRTC;
        if (!AgoraRTC) {
            throw new Error("Agora ekran paylaşımı motoru yüklenemedi");
        }
        if (typeof AgoraRTC.setLogLevel === "function") {
            AgoraRTC.setLogLevel(3);
        }
        if (!client) {
            client = AgoraRTC.createClient({ mode: "rtc", codec: "vp8" });
            client.on("user-published", async (user, mediaType) => {
                // Video-only: ignore audio tracks completely
                if (mediaType !== "video") return;
                try {
                    await client.subscribe(user, "video");
                    const uid = String(user.uid);
                    if (user.videoTrack) {
                        remoteTracks.set(uid, user.videoTrack);
                        if (typeof remoteChangeCb === "function") {
                            remoteChangeCb(uid, true);
                        }
                    }
                } catch (_) {}
            });
            client.on("user-unpublished", (user, mediaType) => {
                if (mediaType !== "video") return;
                const uid = String(user.uid);
                remoteTracks.delete(uid);
                if (typeof remoteChangeCb === "function") {
                    remoteChangeCb(uid, false);
                }
            });
            client.on("user-left", (user) => {
                const uid = String(user.uid);
                if (remoteTracks.has(uid)) {
                    remoteTracks.delete(uid);
                    if (typeof remoteChangeCb === "function") {
                        remoteChangeCb(uid, false);
                    }
                }
            });
        }
        return client;
    }

    async function ensureJoined(appId, channelName, userId, token) {
        if (!appId) {
            throw new Error("AGORA_SCREEN_APP_ID yapılandırılmamış");
        }
        const c = ensureClient();
        if (joinedChannel === channelName && joinedAppId === appId) {
            return c;
        }
        if (connectPromise) {
            await connectPromise;
            if (joinedChannel === channelName && joinedAppId === appId) {
                return c;
            }
        }
        connectPromise = (async () => {
            if (joinedChannel) {
                await stopShareInternal();
                remoteTracks.clear();
                try { await c.leave(); } catch (_) {}
                joinedChannel = null;
                joinedAppId = null;
            }
            await c.join(appId, channelName, token || null, userId || null);
            joinedChannel = channelName;
            joinedAppId = appId;
        })();
        try {
            await connectPromise;
        } finally {
            connectPromise = null;
        }
        return c;
    }

    async function stopShareInternal() {
        try {
            if (window.__TAURI__ || window.__TAURI_INTERNALS__) {
                await tauriInvoke("stop_native_capture").catch(() => {});
            }
        } catch (_) {}
        if (nativeStream) {
            try { nativeStream.getTracks().forEach((tr) => tr.stop()); } catch (_) {}
            nativeStream = null;
        }
        nativeCanvas = null;
        const t = localTrack;
        localTrack = null;
        if (t) {
            try {
                if (client && joinedChannel) {
                    await client.unpublish([t]);
                }
            } catch (_) {}
            try { t.stop(); } catch (_) {}
            try { t.close(); } catch (_) {}
        }
    }

    return {
        listSources: async function () {
            const list = await tauriInvoke("list_capture_sources");
            return JSON.stringify(list || []);
        },

        startNativeShare: async function (appId, channelName, userId, token, sourceId, mode, onRemoteChange, onLocalStopped) {
            if (typeof onRemoteChange === "function") {
                remoteChangeCb = onRemoteChange;
            }
            if (typeof onLocalStopped === "function") {
                localStoppedCb = onLocalStopped;
            }

            const AgoraRTC = window.AgoraRTC;
            const c = await ensureJoined(appId, channelName, userId, token);
            await stopShareInternal();

            const canvas = document.createElement("canvas");
            canvas.width = 1280;
            canvas.height = 720;
            const ctx = canvas.getContext("2d");
            ctx.fillStyle = "#0b0d12";
            ctx.fillRect(0, 0, 1280, 720);
            nativeCanvas = canvas;

            let decoding = false;
            const channel = createTauriChannel(async (payload) => {
                if (!nativeCanvas || decoding) return;
                decoding = true;
                try {
                    const bytes = payload instanceof ArrayBuffer
                        ? payload
                        : (payload && payload.buffer ? payload.buffer : payload);
                    const blob = new Blob([bytes], { type: "image/jpeg" });
                    const bmp = await createImageBitmap(blob);
                    if (nativeCanvas) {
                        ctx.drawImage(bmp, 0, 0, 1280, 720);
                    }
                    bmp.close();
                } catch (_) {
                } finally {
                    decoding = false;
                }
            });

            await tauriInvoke("start_native_capture", {
                sourceId,
                onFrame: channel,
            });

            const stream = canvas.captureStream(30);
            nativeStream = stream;
            const mediaTrack = stream.getVideoTracks()[0];
            if (!mediaTrack) {
                throw new Error("Video akışı oluşturulamadı");
            }

            const isGame = mode === "game";
            const track = AgoraRTC.createCustomVideoTrack({
                mediaStreamTrack: mediaTrack,
                optimizationMode: isGame ? "motion" : "detail",
            });
            localTrack = track;
            await c.publish([track]);
            return true;
        },

        connectViewer: async function (appId, channelName, userId, token, onRemoteChange) {
            if (typeof onRemoteChange === "function") {
                remoteChangeCb = onRemoteChange;
            }
            await ensureJoined(appId, channelName, userId, token);
            return true;
        },

        startShare: async function (appId, channelName, userId, token, mode, onRemoteChange, onLocalStopped) {
            if (typeof onRemoteChange === "function") {
                remoteChangeCb = onRemoteChange;
            }
            if (typeof onLocalStopped === "function") {
                localStoppedCb = onLocalStopped;
            }

            const AgoraRTC = window.AgoraRTC;
            const c = await ensureJoined(appId, channelName, userId, token);
            await stopShareInternal();

            const isGame = mode === "game";
            // 720p @ 30 FPS, video-only ("disable" audio)
            const track = await AgoraRTC.createScreenVideoTrack(
                {
                    encoderConfig: {
                        width: 1280,
                        height: 720,
                        frameRate: 30,
                        bitrateMin: 800,
                        bitrateMax: 2500,
                    },
                    optimizationMode: isGame ? "motion" : "detail",
                    screenSourceType: isGame ? "window" : "screen",
                },
                "disable"
            );

            // Handle OS/browser floating "Stop sharing" button
            track.on("track-ended", async () => {
                await stopShareInternal();
                if (typeof localStoppedCb === "function") {
                    localStoppedCb();
                }
            });

            localTrack = track;
            await c.publish([track]);
            return true;
        },

        stopShare: async function () {
            await stopShareInternal();
        },

        playRemoteVideo: function (uid, containerId) {
            const el = clearEl(containerId);
            if (!el) return false;
            const track = remoteTracks.get(String(uid));
            if (!track) return false;
            track.play(el, { fit: "contain" });
            return true;
        },

        playLocalPreview: function (containerId) {
            const el = clearEl(containerId);
            if (!el || !localTrack) return false;
            localTrack.play(el, { fit: "contain" });
            return true;
        },

        hasRemoteVideo: function (uid) {
            return remoteTracks.has(String(uid));
        },

        toggleFullscreen: function (containerId) {
            const el = document.getElementById(containerId);
            if (!el) return;
            if (document.fullscreenElement) {
                document.exitFullscreen().catch(() => {});
            } else if (typeof el.requestFullscreen === "function") {
                el.requestFullscreen().catch(() => {});
            }
        },

        leave: async function () {
            await stopShareInternal();
            remoteTracks.clear();
            remoteChangeCb = null;
            localStoppedCb = null;
            if (client && joinedChannel) {
                try { await client.leave(); } catch (_) {}
            }
            joinedChannel = null;
            joinedAppId = null;
        },
    };
})();
