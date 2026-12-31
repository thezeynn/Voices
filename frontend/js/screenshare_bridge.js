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
