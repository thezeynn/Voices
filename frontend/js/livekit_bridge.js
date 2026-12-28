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
            audioCaptureDefaults: {
                echoCancellation: true,
                noiseSuppression: true,
                autoGainControl: true,
                channelCount: 1,
                sampleRate: 48000,
            },
            publishDefaults: {
                audioPreset: LivekitClient.AudioPresets ? LivekitClient.AudioPresets.speech : undefined,
                dtx: false,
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
        return true;
    }

    async function leave() {
        if (room) {
            await room.disconnect();
            room = null;
        }
        document.querySelectorAll("audio[data-voices-audio]").forEach((el) => el.remove());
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
