// Window controls bridge for custom themed Tauri titlebar
window.VoicesWindow = (function () {
    function invoke(cmd, args) {
        if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
            return window.__TAURI__.core.invoke(cmd, args);
        }
        if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === "function") {
            return window.__TAURI_INTERNALS__.invoke(cmd, args);
        }
        return Promise.resolve();
    }
    return {
        minimize: () => invoke("win_minimize"),
        toggleMaximize: () => invoke("win_toggle_maximize"),
        close: () => invoke("win_close"),
        startDragging: () => invoke("win_start_dragging"),
        startResize: (direction) => invoke("win_start_resize", { direction }),
        openExternal: (url) => {
            if (window.__TAURI__ || window.__TAURI_INTERNALS__) {
                return invoke("open_external", { url });
            }
            window.open(url, "_blank", "noopener,noreferrer");
            return Promise.resolve();
        },
    };
})();

// Block F5 and Ctrl/Cmd+R page reload inside the desktop app
document.addEventListener("keydown", function (e) {
    if (
        e.key === "F5" ||
        ((e.ctrlKey || e.metaKey) && (e.key === "r" || e.key === "R"))
    ) {
        e.preventDefault();
        e.stopPropagation();
    }
}, true);

// UI helpers for scrolling and file downloads
window.VoicesUI = {
    scrollToBottom: function (el) {
        if (!el) return;
        const jump = () => {
            el.scrollTop = el.scrollHeight;
        };
        jump();
        requestAnimationFrame(jump);
        setTimeout(jump, 60);
    },
    downloadFile: async function (url, fileName) {
        try {
            const resp = await fetch(url);
            if (!resp.ok) throw new Error("Download failed");
            const blob = await resp.blob();
            const blobUrl = URL.createObjectURL(blob);
            const a = document.createElement("a");
            a.href = blobUrl;
            a.download = fileName || "dosya";
            document.body.appendChild(a);
            a.click();
            a.remove();
            setTimeout(() => URL.revokeObjectURL(blobUrl), 5000);
        } catch (_) {
            if (window.VoicesWindow && typeof window.VoicesWindow.openExternal === "function") {
                window.VoicesWindow.openExternal(url);
            }
        }
    },
};

// Synthesized subtle voice join/leave sound effects (zero external assets)
window.VoicesAudioFX = (function () {
    let ctx = null;
    function getCtx() {
        if (!ctx) {
            const AC = window.AudioContext || window.webkitAudioContext;
            if (AC) ctx = new AC();
        }
        if (ctx && ctx.state === "suspended") {
            ctx.resume().catch(() => {});
        }
        return ctx;
    }
    function tone(freq, startOffset, duration, gainPeak) {
        const c = getCtx();
        if (!c) return;
        const now = c.currentTime + startOffset;
        const osc = c.createOscillator();
        const gain = c.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(freq, now);
        gain.gain.setValueAtTime(0.0001, now);
        gain.gain.exponentialRampToValueAtTime(gainPeak, now + 0.015);
        gain.gain.exponentialRampToValueAtTime(0.0001, now + duration);
        osc.connect(gain);
        gain.connect(c.destination);
        osc.start(now);
        osc.stop(now + duration + 0.02);
    }
    return {
        playJoin: function () {
            tone(523.25, 0.0, 0.11, 0.12);
            tone(659.25, 0.075, 0.16, 0.14);
        },
        playLeave: function () {
            tone(523.25, 0.0, 0.11, 0.11);
            tone(392.00, 0.075, 0.17, 0.12);
        },
        playMute: function () {
            tone(480.0, 0.0, 0.08, 0.12);
            tone(330.0, 0.06, 0.12, 0.13);
        },
        playUnmute: function () {
            tone(360.0, 0.0, 0.08, 0.12);
            tone(540.0, 0.06, 0.12, 0.14);
        },
        playDeafen: function () {
            tone(340.0, 0.0, 0.09, 0.12);
            tone(220.0, 0.07, 0.14, 0.13);
        },
        playUndeafen: function () {
            tone(440.0, 0.0, 0.09, 0.12);
            tone(660.0, 0.07, 0.14, 0.14);
        },
    };
})();

// Real-time audio bridge for Voices
window.VoicesVoice = (function () {
    let room = null;
    let isMuted = false;
    let isDeafened = false;
    let audioCtx = null;
    const participantAudioNodes = new Map();
    let pttEnabled = false;
    let pttKey = "Space";
    let pttCallback = null;
    let pttActiveDown = false;

    function loadAudioPrefs() {
        try {
            const raw = localStorage.getItem("voices_audio_prefs");
            const parsed = raw ? JSON.parse(raw) : {};
            return {
                pttEnabled: !!parsed.pttEnabled,
                pttKey: parsed.pttKey || "Space",
                noiseSuppression: parsed.noiseSuppression !== false,
                inputDeviceId: parsed.inputDeviceId || "",
            };
        } catch (_) {
            return { pttEnabled: false, pttKey: "Space", noiseSuppression: true, inputDeviceId: "" };
        }
    }

    function saveAudioPrefs(prefs) {
        try {
            localStorage.setItem("voices_audio_prefs", JSON.stringify(prefs));
        } catch (_) {}
    }

    function getAudioPrefs() {
        return JSON.stringify(loadAudioPrefs());
    }

    function setAudioPrefs(nextPttEnabled, nextPttKey, nextNoiseSuppression, nextInputDeviceId) {
        const prefs = {
            pttEnabled: !!nextPttEnabled,
            pttKey: nextPttKey || "Space",
            noiseSuppression: !!nextNoiseSuppression,
            inputDeviceId: nextInputDeviceId || "",
        };
        saveAudioPrefs(prefs);
        pttEnabled = prefs.pttEnabled;
        pttKey = prefs.pttKey;
        if (!pttEnabled) {
            pttActiveDown = false;
        }
    }

    async function listAudioInputs() {
        if (!navigator.mediaDevices || !navigator.mediaDevices.enumerateDevices) {
            return JSON.stringify([]);
        }
        try {
            const devices = await navigator.mediaDevices.enumerateDevices();
            const inputs = devices
                .filter((d) => d.kind === "audioinput")
                .map((d, idx) => ({
                    deviceId: d.deviceId || "",
                    label: d.label || ("Mikrofon " + (idx + 1)),
                }));
            return JSON.stringify(inputs);
        } catch (_) {
            return JSON.stringify([]);
        }
    }

    async function setInputDevice(deviceId) {
        const prefs = loadAudioPrefs();
        prefs.inputDeviceId = deviceId || "";
        saveAudioPrefs(prefs);
        if (room && typeof room.switchActiveDevice === "function" && deviceId) {
            await room.switchActiveDevice("audioinput", deviceId);
        }
    }

    function isTypingTarget(target) {
        if (!target) return false;
        const tag = (target.tagName || "").toLowerCase();
        return tag === "input" || tag === "textarea" || tag === "select" || !!target.isContentEditable;
    }

    window.addEventListener("keydown", (e) => {
        if (!pttEnabled || !room || pttActiveDown) return;
        if (isTypingTarget(e.target)) return;
        if (e.code === pttKey) {
            e.preventDefault();
            pttActiveDown = true;
            setMuted(false).catch(() => {});
            if (typeof pttCallback === "function") pttCallback(false);
        }
    }, true);

    window.addEventListener("keyup", (e) => {
        if (!pttEnabled || !room || !pttActiveDown) return;
        if (e.code === pttKey) {
            e.preventDefault();
            pttActiveDown = false;
            setMuted(true).catch(() => {});
            if (typeof pttCallback === "function") pttCallback(true);
        }
    }, true);

    window.addEventListener("blur", () => {
        if (pttEnabled && room && pttActiveDown) {
            pttActiveDown = false;
            setMuted(true).catch(() => {});
            if (typeof pttCallback === "function") pttCallback(true);
        }
    });

    function setPttListener(enabled, keyCode, onMuteChange) {
        pttEnabled = !!enabled;
        pttKey = keyCode || "Space";
        pttCallback = typeof onMuteChange === "function" ? onMuteChange : null;
        if (!pttEnabled) {
            pttActiveDown = false;
        }
    }

    function loadVolumes() {
        try {
            const raw = localStorage.getItem("voices_user_volumes");
            return raw ? JSON.parse(raw) : {};
        } catch (_) {
            return {};
        }
    }

    function saveVolumes(map) {
        try {
            localStorage.setItem("voices_user_volumes", JSON.stringify(map));
        } catch (_) {}
    }

    function getUserVolume(userId) {
        if (!userId) return 1.0;
        const map = loadVolumes();
        const v = Number(map[userId]);
        return Number.isFinite(v) ? Math.max(0, Math.min(2.0, v)) : 1.0;
    }

    function getAudioCtx() {
        if (!audioCtx) {
            const AC = window.AudioContext || window.webkitAudioContext;
            if (AC) audioCtx = new AC({ latencyHint: "interactive" });
        }
        if (audioCtx && audioCtx.state === "suspended") {
            audioCtx.resume().catch(() => {});
        }
        return audioCtx;
    }

    function ensureGainNode(entry) {
        if (entry.gainNode) return entry.gainNode;
        try {
            const ctx = getAudioCtx();
            if (!ctx || !entry.el) return null;
            const src = ctx.createMediaElementSource(entry.el);
            const gain = ctx.createGain();
            src.connect(gain);
            gain.connect(ctx.destination);
            entry.el.volume = 1.0;
            entry.gainNode = gain;
            return gain;
        } catch (_) {
            return null;
        }
    }

    function applyVolumeToNode(userId, vol) {
        const entry = participantAudioNodes.get(userId);
        if (!entry) return;
        if (vol > 1.0) {
            const gain = ensureGainNode(entry);
            if (gain) {
                gain.gain.value = isDeafened ? 0 : vol;
                return;
            }
        }
        if (entry.gainNode) {
            entry.gainNode.gain.value = isDeafened ? 0 : vol;
        } else if (entry.el) {
            entry.el.volume = Math.max(0, Math.min(1.0, vol));
        }
    }

    function setUserVolume(userId, volume) {
        if (!userId) return;
        const vol = Math.max(0, Math.min(2.0, Number(volume) || 0));
        const map = loadVolumes();
        map[userId] = vol;
        saveVolumes(map);
        applyVolumeToNode(userId, vol);
    }

    async function join(livekitUrl, token, stunUrl, turnUrl, turnUser, turnPass, onSpeakingChange) {
        if (room) {
            await leave();
        }
        const LivekitClient = window.LivekitClient;
        if (!LivekitClient) {
            throw new Error("Ses motoru yüklenemedi");
        }

        const iceServers = [];
        if (stunUrl) {
            iceServers.push({ urls: stunUrl });
        }
        if (turnUrl && turnUser && turnPass) {
            iceServers.push({
                urls: turnUrl,
                username: turnUser,
                credential: turnPass,
            });
        }

        const prefs = loadAudioPrefs();
        pttEnabled = prefs.pttEnabled;
        pttKey = prefs.pttKey;
        if (pttEnabled) {
            isMuted = true;
        }

        room = new LivekitClient.Room({
            adaptiveStream: false,
            dynacast: false,
            disconnectOnPageLeave: true,
            stopLocalTrackOnUnpublish: true,
            audioCaptureDefaults: {
                deviceId: prefs.inputDeviceId ? { exact: prefs.inputDeviceId } : undefined,
                echoCancellation: true,
                noiseSuppression: prefs.noiseSuppression,
                autoGainControl: true,
                channelCount: 1,
                sampleRate: 48000,
                latency: 0,
            },
            publishDefaults: {
                audioPreset: LivekitClient.AudioPresets ? LivekitClient.AudioPresets.speech : undefined,
                dtx: false,
                red: false,
            },
            rtcConfig: iceServers.length > 0 ? { iceServers } : undefined,
        });

        room.on(LivekitClient.RoomEvent.TrackSubscribed, (track, _publication, participant) => {
            if (track.kind === LivekitClient.Track.Kind.Audio) {
                try {
                    if (track.receiver) {
                        if ("playoutDelayHint" in track.receiver) track.receiver.playoutDelayHint = 0;
                        if ("jitterBufferTarget" in track.receiver) track.receiver.jitterBufferTarget = 0;
                    }
                } catch (_) {}
                const uid = participant && participant.identity ? String(participant.identity) : "";
                const vol = getUserVolume(uid);
                const el = track.attach();
                el.autoplay = true;
                el.playsInline = true;
                el.muted = isDeafened;
                el.volume = Math.max(0, Math.min(1.0, vol));
                el.dataset.voicesAudio = "1";
                if (uid) el.dataset.voicesUser = uid;

                const entry = { el, gainNode: null };
                if (uid) {
                    participantAudioNodes.set(uid, entry);
                }
                if (vol > 1.0) {
                    const gain = ensureGainNode(entry);
                    if (gain) {
                        gain.gain.value = isDeafened ? 0 : vol;
                    }
                }

                document.body.appendChild(el);
                if (typeof el.play === "function") {
                    el.play().catch(() => {});
                }
            }
        });

        room.on(LivekitClient.RoomEvent.TrackUnsubscribed, (track, _publication, participant) => {
            const uid = participant && participant.identity ? String(participant.identity) : "";
            if (uid) {
                participantAudioNodes.delete(uid);
            }
            track.detach().forEach((el) => el.remove());
        });

        room.on(LivekitClient.RoomEvent.AudioPlaybackStatusChanged, () => {
            if (room && !room.canPlaybackAudio) {
                room.startAudio().catch(() => {});
            }
        });

        room.on(LivekitClient.RoomEvent.ActiveSpeakersChanged, (speakers) => {
            if (typeof onSpeakingChange === "function" && room && room.localParticipant) {
                const localSpeaking = speakers.some(
                    (s) => s.identity === room.localParticipant.identity
                );
                onSpeakingChange(localSpeaking);
            }
        });

        await room.connect(livekitUrl, token);
        if (room.localParticipant && LivekitClient.ParticipantEvent && typeof onSpeakingChange === "function") {
            room.localParticipant.on(LivekitClient.ParticipantEvent.IsSpeakingChanged, (speaking) => {
                onSpeakingChange(!!speaking);
            });
        }
        if (typeof room.startAudio === "function") {
            await room.startAudio().catch(() => {});
        }
        await room.localParticipant.setMicrophoneEnabled(!isMuted);
        if (window.VoicesAudioFX) window.VoicesAudioFX.playJoin();
        return true;
    }

    async function leave() {
        const hadRoom = !!room;
        if (room) {
            await room.disconnect();
            room = null;
        }
        participantAudioNodes.clear();
        document.querySelectorAll("audio[data-voices-audio]").forEach((el) => el.remove());
        if (hadRoom && window.VoicesAudioFX) window.VoicesAudioFX.playLeave();
    }

    async function setMuted(muted) {
        const next = !!muted;
        if (next !== isMuted && window.VoicesAudioFX) {
            if (next) window.VoicesAudioFX.playMute();
            else window.VoicesAudioFX.playUnmute();
        }
        isMuted = next;
        if (room && room.localParticipant) {
            await room.localParticipant.setMicrophoneEnabled(!isMuted);
        }
    }

    function setDeafened(deafened) {
        const next = !!deafened;
        if (next !== isDeafened && window.VoicesAudioFX) {
            if (next) window.VoicesAudioFX.playDeafen();
            else window.VoicesAudioFX.playUndeafen();
        }
        isDeafened = next;
        document.querySelectorAll("audio[data-voices-audio]").forEach((el) => {
            el.muted = isDeafened;
        });
        participantAudioNodes.forEach((entry, uid) => {
            if (entry.gainNode) {
                entry.gainNode.gain.value = isDeafened ? 0 : getUserVolume(uid);
            }
        });
    }

    return {
        join,
        leave,
        setMuted,
        setDeafened,
        setUserVolume,
        getUserVolume,
        listAudioInputs,
        setInputDevice,
        getAudioPrefs,
        setAudioPrefs,
        setPttListener,
    };
})();
