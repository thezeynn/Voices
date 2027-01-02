// Separate Agora Screen Share module for Voices (720p / 30 FPS, Video-Only)
window.VoicesScreenShare = (function () {
    let client = null;
    let joinedChannel = null;
    let joinedAppId = null;
    let localTrack = null;
    let localAudioTrack = null;
    let loopbackAudioCtx = null;
    let loopbackWorkletNode = null;
    const remoteTracks = new Map();
    const remoteAudioTracks = new Map();
    let activeWatchingUid = null;
    let streamVolume = (() => {
        try {
            const v = Number(localStorage.getItem("voices_stream_volume"));
            return Number.isFinite(v) ? Math.max(0, Math.min(100, Math.round(v))) : 100;
        } catch (_) {
            return 100;
        }
    })();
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
                const uid = String(user.uid);
                if (mediaType === "video") {
                    try {
                        await client.subscribe(user, "video");
                        if (user.videoTrack) {
                            remoteTracks.set(uid, user.videoTrack);
                            if (typeof remoteChangeCb === "function") {
                                remoteChangeCb(uid, true);
                            }
                        }
                    } catch (_) {}
                } else if (mediaType === "audio") {
                    try {
                        await client.subscribe(user, "audio");
                        if (user.audioTrack) {
                            remoteAudioTracks.set(uid, user.audioTrack);
                            if (activeWatchingUid === uid) {
                                try {
                                    user.audioTrack.setVolume(streamVolume);
                                    user.audioTrack.play();
                                } catch (_) {}
                            }
                        }
                    } catch (_) {}
                }
            });
            client.on("user-unpublished", (user, mediaType) => {
                const uid = String(user.uid);
                if (mediaType === "video") {
                    remoteTracks.delete(uid);
                    if (typeof remoteChangeCb === "function") {
                        remoteChangeCb(uid, false);
                    }
                } else if (mediaType === "audio") {
                    const at = remoteAudioTracks.get(uid);
                    if (at) {
                        try { at.stop(); } catch (_) {}
                        remoteAudioTracks.delete(uid);
                    }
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
                const at = remoteAudioTracks.get(uid);
                if (at) {
                    try { at.stop(); } catch (_) {}
                    remoteAudioTracks.delete(uid);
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
                await tauriInvoke("stop_audio_loopback").catch(() => {});
            }
        } catch (_) {}
        if (loopbackWorkletNode) {
            try { loopbackWorkletNode.disconnect(); } catch (_) {}
            loopbackWorkletNode = null;
        }
        if (loopbackAudioCtx) {
            try { await loopbackAudioCtx.close(); } catch (_) {}
            loopbackAudioCtx = null;
        }
        if (nativeStream) {
            try { nativeStream.getTracks().forEach((tr) => tr.stop()); } catch (_) {}
            nativeStream = null;
        }
        nativeCanvas = null;
        const toUnpublish = [];
        const t = localTrack;
        localTrack = null;
        if (t) toUnpublish.push(t);
        const at = localAudioTrack;
        localAudioTrack = null;
        if (at) toUnpublish.push(at);
        if (toUnpublish.length > 0) {
            try {
                if (client && joinedChannel) {
                    await client.unpublish(toUnpublish);
                }
            } catch (_) {}
            for (const tr of toUnpublish) {
                try { tr.stop(); } catch (_) {}
                try { tr.close(); } catch (_) {}
            }
        }
    }

    async function setupLoopbackAudioTrack(AgoraRTC, sourceId) {
        const AC = window.AudioContext || window.webkitAudioContext;
        if (!AC || !AC.prototype) throw new Error("AudioContext desteklenmiyor");
        const ctx = new AC({ sampleRate: 48000 });
        if (ctx.state === "suspended") {
            await ctx.resume().catch(() => {});
        }
        const processorCode = `
            class VoicesPcmProcessor extends AudioWorkletProcessor {
                constructor() {
                    super();
                    this.cap = 48000 * 2; // 1s stereo ring buffer
                    this.buf = new Float32Array(this.cap);
                    this.writeIdx = 0;
                    this.readIdx = 0;
                    this.avail = 0;
                    this.port.onmessage = (e) => {
                        const f = new Float32Array(e.data);
                        for (let i = 0; i < f.length; i++) {
                            this.buf[this.writeIdx] = f[i];
                            this.writeIdx = (this.writeIdx + 1) % this.cap;
                        }
                        this.avail = Math.min(this.avail + f.length, this.cap);
                        // Keep latency bounded under ~120ms (48000 * 0.12 * 2 = 11520 samples)
                        if (this.avail > 11520) {
                            const skip = this.avail - 3840;
                            this.readIdx = (this.readIdx + skip) % this.cap;
                            this.avail -= skip;
                        }
                    };
                }
                process(inputs, outputs) {
                    const out = outputs[0];
                    if (!out || out.length < 2) return true;
                    const left = out[0];
                    const right = out[1];
                    const frames = left.length;
                    if (this.avail < frames * 2) {
                        left.fill(0);
                        right.fill(0);
                        return true;
                    }
                    for (let i = 0; i < frames; i++) {
                        left[i] = this.buf[this.readIdx];
                        this.readIdx = (this.readIdx + 1) % this.cap;
                        right[i] = this.buf[this.readIdx];
                        this.readIdx = (this.readIdx + 1) % this.cap;
                    }
                    this.avail -= frames * 2;
                    return true;
                }
            }
            registerProcessor("voices-pcm-processor", VoicesPcmProcessor);
        `;
        const blob = new Blob([processorCode], { type: "application/javascript" });
        const blobUrl = URL.createObjectURL(blob);
        try {
            await ctx.audioWorklet.addModule(blobUrl);
        } finally {
            URL.revokeObjectURL(blobUrl);
        }
        const node = new AudioWorkletNode(ctx, "voices-pcm-processor", {
            numberOfInputs: 0,
            numberOfOutputs: 1,
            outputChannelCount: [2],
        });
        const dest = ctx.createMediaStreamDestination();
        node.connect(dest);

        const audioChannel = createTauriChannel((payload) => {
            try {
                const bytes = payload instanceof ArrayBuffer
                    ? payload
                    : (payload && payload.buffer
                        ? payload.buffer.slice(payload.byteOffset || 0, (payload.byteOffset || 0) + payload.byteLength)
                        : payload);
                if (bytes && bytes.byteLength > 0) {
                    node.port.postMessage(bytes, [bytes]);
                }
            } catch (_) {}
        });

        await tauriInvoke("start_audio_loopback", {
            sourceId,
            onAudio: audioChannel,
        });

        const mediaAudioTrack = dest.stream.getAudioTracks()[0];
        if (!mediaAudioTrack) {
            throw new Error("Ses akışı oluşturulamadı");
        }
        loopbackAudioCtx = ctx;
        loopbackWorkletNode = node;
        return AgoraRTC.createCustomAudioTrack({ mediaStreamTrack: mediaAudioTrack });
    }

    return {
        listSources: async function () {
            const list = await tauriInvoke("list_capture_sources");
            return JSON.stringify(list || []);
        },

        startNativeShare: async function (appId, channelName, userId, token, sourceId, mode, shareAudio, onRemoteChange, onLocalStopped) {
            if (typeof onRemoteChange === "function") {
                remoteChangeCb = onRemoteChange;
            }
            if (typeof onLocalStopped === "function") {
                localStoppedCb = onLocalStopped;
            }

            const AgoraRTC = window.AgoraRTC;
            await stopShareInternal();
            if (joinedChannel && (joinedChannel !== channelName || joinedAppId !== appId)) {
                remoteTracks.clear();
                if (client) {
                    try { await client.leave(); } catch (_) {}
                }
                joinedChannel = null;
                joinedAppId = null;
            }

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

            const joinPromise = ensureJoined(appId, channelName, userId, token);
            const capturePromise = tauriInvoke("start_native_capture", {
                sourceId,
                onFrame: channel,
            });
            const audioPromise = shareAudio
                ? setupLoopbackAudioTrack(AgoraRTC, sourceId).catch((err) => {
                    console.warn("WASAPI loopback audio unavailable, continuing video-only:", err);
                    return null;
                })
                : Promise.resolve(null);

            const [c, , aTrack] = await Promise.all([joinPromise, capturePromise, audioPromise]);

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
            const tracksToPublish = [track];
            if (aTrack) {
                localAudioTrack = aTrack;
                tracksToPublish.push(aTrack);
            }
            await c.publish(tracksToPublish);
            return true;
        },

        connectViewer: async function (appId, channelName, userId, token, targetUserId, onRemoteChange) {
            if (typeof onRemoteChange === "function") {
                remoteChangeCb = onRemoteChange;
            }
            activeWatchingUid = targetUserId ? String(targetUserId) : null;
            await ensureJoined(appId, channelName, userId, token);
            remoteAudioTracks.forEach((at, uid) => {
                if (uid === activeWatchingUid) {
                    try {
                        at.setVolume(streamVolume);
                        at.play();
                    } catch (_) {}
                } else {
                    try { at.stop(); } catch (_) {}
                }
            });
            return true;
        },

        stopWatching: function () {
            activeWatchingUid = null;
            remoteAudioTracks.forEach((at) => {
                try { at.stop(); } catch (_) {}
            });
        },

        setStreamVolume: function (volPct) {
            const v = Number(volPct);
            streamVolume = Number.isFinite(v) ? Math.max(0, Math.min(100, Math.round(v))) : 100;
            try {
                localStorage.setItem("voices_stream_volume", String(streamVolume));
            } catch (_) {}
            remoteAudioTracks.forEach((at) => {
                try { at.setVolume(streamVolume); } catch (_) {}
            });
        },

        getStreamVolume: function () {
            return streamVolume;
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

        playHoverPreview: function (uid, isSelf, containerId) {
            const el = clearEl(containerId);
            if (!el) return false;
            let mediaTrack = null;
            if (isSelf && localTrack && typeof localTrack.getMediaStreamTrack === "function") {
                mediaTrack = localTrack.getMediaStreamTrack();
            } else {
                const rt = remoteTracks.get(String(uid));
                if (rt && typeof rt.getMediaStreamTrack === "function") {
                    mediaTrack = rt.getMediaStreamTrack();
                }
            }
            if (!mediaTrack) return false;
            const video = document.createElement("video");
            video.autoplay = true;
            video.muted = true;
            video.playsInline = true;
            video.style.width = "100%";
            video.style.height = "100%";
            video.style.objectFit = "contain";
            video.style.display = "block";
            video.srcObject = new MediaStream([mediaTrack]);
            el.appendChild(video);
            video.play().catch(() => {});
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
            activeWatchingUid = null;
            remoteAudioTracks.forEach((at) => {
                try { at.stop(); } catch (_) {}
            });
            remoteAudioTracks.clear();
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
