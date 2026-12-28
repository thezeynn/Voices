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
    };
})();

// Real-time audio bridge for Voices
window.VoicesVoice = (function () {
    let room = null;
    let isMuted = false;
    let isDeafened = false;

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

        room = new LivekitClient.Room({
            adaptiveStream: false,
            dynacast: false,
            disconnectOnPageLeave: true,
            stopLocalTrackOnUnpublish: true,
            audioCaptureDefaults: {
                echoCancellation: true,
                noiseSuppression: true,
                autoGainControl: true,
                channelCount: 1,
                sampleRate: 48000,
            },
            publishDefaults: {
                audioPreset: LivekitClient.AudioPresets ? LivekitClient.AudioPresets.speech : undefined,
                dtx: true,
                red: true,
            },
            rtcConfig: iceServers.length > 0 ? { iceServers } : undefined,
        });

        room.on(LivekitClient.RoomEvent.TrackSubscribed, (track) => {
            if (track.kind === LivekitClient.Track.Kind.Audio) {
                const el = track.attach();
                el.autoplay = true;
                el.playsInline = true;
                el.volume = 1.0;
                el.muted = isDeafened;
                el.dataset.voicesAudio = "1";
                document.body.appendChild(el);
                if (typeof el.play === "function") {
                    el.play().catch(() => {});
                }
            }
        });

        room.on(LivekitClient.RoomEvent.TrackUnsubscribed, (track) => {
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
        document.querySelectorAll("audio[data-voices-audio]").forEach((el) => el.remove());
        if (hadRoom && window.VoicesAudioFX) window.VoicesAudioFX.playLeave();
    }

    async function setMuted(muted) {
        isMuted = !!muted;
        if (room && room.localParticipant) {
            await room.localParticipant.setMicrophoneEnabled(!isMuted);
        }
    }

    function setDeafened(deafened) {
        isDeafened = !!deafened;
        document.querySelectorAll("audio[data-voices-audio]").forEach((el) => {
            el.muted = isDeafened;
        });
    }

    return { join, leave, setMuted, setDeafened };
})();
