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
    let qualityCallback = null;
    let micTestState = null;
    let micProcessor = null;

    function loadAudioPrefs() {
        try {
            const raw = localStorage.getItem("voices_audio_prefs");
            const parsed = raw ? JSON.parse(raw) : {};
            const micVol = Number(parsed.micVolume);
            const masterVol = Number(parsed.masterVolume);
            const gate = Number(parsed.noiseGateThreshold);
            return {
                pttEnabled: !!parsed.pttEnabled,
                pttKey: parsed.pttKey || "Space",
                noiseSuppression: parsed.noiseSuppression !== false,
                inputDeviceId: parsed.inputDeviceId || "",
                outputDeviceId: parsed.outputDeviceId || "",
                audioQuality: parsed.audioQuality === "speech" ? "speech" : "high",
                micVolume: Number.isFinite(micVol) ? Math.max(0, Math.min(200, micVol)) : 100,
                masterVolume: Number.isFinite(masterVol) ? Math.max(0, Math.min(200, masterVol)) : 100,
                noiseGateThreshold: Number.isFinite(gate) ? Math.max(0, Math.min(100, gate)) : 22,
            };
        } catch (_) {
            return {
                pttEnabled: false,
                pttKey: "Space",
                noiseSuppression: true,
                inputDeviceId: "",
                outputDeviceId: "",
                audioQuality: "high",
                micVolume: 100,
                masterVolume: 100,
                noiseGateThreshold: 22,
            };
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

    function setAudioPrefs(
        nextPttEnabled,
        nextPttKey,
        nextNoiseSuppression,
        nextInputDeviceId,
        nextOutputDeviceId,
        nextAudioQuality,
        nextMicVolume,
        nextMasterVolume,
        nextNoiseGateThreshold
    ) {
        const cur = loadAudioPrefs();
        const micVol = Number(nextMicVolume);
        const masterVol = Number(nextMasterVolume);
        const gate = Number(nextNoiseGateThreshold);
        const prefs = {
            pttEnabled: !!nextPttEnabled,
            pttKey: nextPttKey || "Space",
            noiseSuppression: !!nextNoiseSuppression,
            inputDeviceId: nextInputDeviceId || "",
            outputDeviceId: nextOutputDeviceId || "",
            audioQuality: nextAudioQuality === "speech" ? "speech" : "high",
            micVolume: Number.isFinite(micVol) ? Math.max(0, Math.min(200, micVol)) : cur.micVolume,
            masterVolume: Number.isFinite(masterVol) ? Math.max(0, Math.min(200, masterVol)) : cur.masterVolume,
            noiseGateThreshold: Number.isFinite(gate) ? Math.max(0, Math.min(100, gate)) : cur.noiseGateThreshold,
        };
        saveAudioPrefs(prefs);
        pttEnabled = prefs.pttEnabled;
        pttKey = prefs.pttKey;
        if (!pttEnabled) {
            pttActiveDown = false;
        }
        applyLiveMicControls(prefs);
        applyAllParticipantVolumes();
    }

    function applyLiveMicControls(prefs) {
        if (micProcessor) {
            micProcessor.micGain.gain.setTargetAtTime(prefs.micVolume / 100, micProcessor.ctx.currentTime, 0.015);
            micProcessor.gateThresholdPct = prefs.noiseGateThreshold;
        }
        if (micTestState && micTestState.micGain) {
            micTestState.micGain.gain.setTargetAtTime(prefs.micVolume / 100, micTestState.ctx.currentTime, 0.015);
            if (micTestState.proc) {
                micTestState.proc.gateThresholdPct = prefs.noiseGateThreshold;
            }
        }
    }

    function setMicVolume(volumePct) {
        const prefs = loadAudioPrefs();
        prefs.micVolume = Math.max(0, Math.min(200, Number(volumePct) || 0));
        saveAudioPrefs(prefs);
        applyLiveMicControls(prefs);
    }

    function setMasterVolume(volumePct) {
        const prefs = loadAudioPrefs();
        prefs.masterVolume = Math.max(0, Math.min(200, Number(volumePct) || 0));
        saveAudioPrefs(prefs);
        applyAllParticipantVolumes();
        if (micTestState && micTestState.outGain) {
            micTestState.outGain.gain.setTargetAtTime(
                isDeafened ? 0 : (prefs.masterVolume / 100),
                micTestState.ctx.currentTime,
                0.015
            );
        }
    }

    function setNoiseGate(thresholdPct) {
        const prefs = loadAudioPrefs();
        prefs.noiseGateThreshold = Math.max(0, Math.min(100, Number(thresholdPct) || 0));
        saveAudioPrefs(prefs);
        applyLiveMicControls(prefs);
    }

    function stopMicProcessor() {
        if (!micProcessor) return;
        try {
            if (micProcessor.timerId) clearInterval(micProcessor.timerId);
            if (micProcessor.rawStream) {
                micProcessor.rawStream.getTracks().forEach((t) => t.stop());
            }
            if (micProcessor.destStream) {
                micProcessor.destStream.getTracks().forEach((t) => t.stop());
            }
            if (micProcessor.ctx) {
                micProcessor.ctx.close().catch(() => {});
            }
        } catch (_) {}
        micProcessor = null;
    }

    async function createProcessedMic(prefs) {
        const rawStream = await navigator.mediaDevices.getUserMedia({
            audio: {
                deviceId: prefs.inputDeviceId ? { exact: prefs.inputDeviceId } : undefined,
                echoCancellation: true,
                noiseSuppression: prefs.noiseSuppression,
                autoGainControl: true,
                channelCount: 1,
                sampleRate: 48000,
                latency: 0,
            },
        });

        const AC = window.AudioContext || window.webkitAudioContext;
        if (!AC) {
            return {
                rawStream,
                destStream: rawStream,
                track: rawStream.getAudioTracks()[0],
                ctx: null,
                micGain: { gain: { setTargetAtTime: () => {} } },
                gateThresholdPct: prefs.noiseGateThreshold,
                timerId: null,
            };
        }

        const ctx = new AC({ latencyHint: "interactive" });
        if (ctx.state === "suspended") {
            await ctx.resume().catch(() => {});
        }
        const src = ctx.createMediaStreamSource(rawStream);

        // 110 Hz high-pass filter cuts low-frequency fan/desk hum
        const highpass = ctx.createBiquadFilter();
        highpass.type = "highpass";
        highpass.frequency.value = 110;
        highpass.Q.value = 0.707;

        const micGain = ctx.createGain();
        micGain.gain.value = prefs.micVolume / 100;

        const analyser = ctx.createAnalyser();
        analyser.fftSize = 256;
        const dataArray = new Uint8Array(analyser.frequencyBinCount);

        const gateGain = ctx.createGain();
        gateGain.gain.value = 1.0;

        const compressor = ctx.createDynamicsCompressor();
        compressor.threshold.value = -18;
        compressor.knee.value = 12;
        compressor.ratio.value = 3;
        compressor.attack.value = 0.003;
        compressor.release.value = 0.15;

        const dest = ctx.createMediaStreamDestination();

        src.connect(highpass);
        highpass.connect(micGain);
        micGain.connect(analyser);
        micGain.connect(gateGain);
        gateGain.connect(compressor);
        compressor.connect(dest);

        const proc = {
            rawStream,
            destStream: dest.stream,
            track: dest.stream.getAudioTracks()[0],
            ctx,
            micGain,
            gateGain,
            analyser,
            dataArray,
            gateThresholdPct: prefs.noiseGateThreshold,
            lastOpenAt: performance.now(),
            isOpen: true,
            timerId: null,
        };

        // 50 Hz noise gate loop (runs reliably even when window is unfocused)
        proc.timerId = setInterval(() => {
            if (proc.gateThresholdPct <= 0) {
                if (!proc.isOpen) {
                    proc.isOpen = true;
                    proc.gateGain.gain.setTargetAtTime(1.0, ctx.currentTime, 0.008);
                }
                return;
            }
            analyser.getByteTimeDomainData(dataArray);
            let sum = 0;
            for (let i = 0; i < dataArray.length; i++) {
                const v = (dataArray[i] - 128) / 128;
                sum += v * v;
            }
            const rms = Math.sqrt(sum / dataArray.length);
            const levelPct = Math.min(100, rms * 280);
            const now = performance.now();

            if (levelPct >= proc.gateThresholdPct) {
                proc.lastOpenAt = now;
                if (!proc.isOpen) {
                    proc.isOpen = true;
                    proc.gateGain.gain.setTargetAtTime(1.0, ctx.currentTime, 0.008);
                }
            } else if (proc.isOpen && (now - proc.lastOpenAt) > 220) {
                proc.isOpen = false;
                proc.gateGain.gain.setTargetAtTime(0.0, ctx.currentTime, 0.04);
            }
        }, 20);

        return proc;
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

    async function listAudioOutputs() {
        if (!navigator.mediaDevices || !navigator.mediaDevices.enumerateDevices) {
            return JSON.stringify([]);
        }
        try {
            const devices = await navigator.mediaDevices.enumerateDevices();
            const outputs = devices
                .filter((d) => d.kind === "audiooutput")
                .map((d, idx) => ({
                    deviceId: d.deviceId || "",
                    label: d.label || ("Hoparlör " + (idx + 1)),
                }));
            return JSON.stringify(outputs);
        } catch (_) {
            return JSON.stringify([]);
        }
    }

    async function applyOutputDeviceToElement(el, deviceId) {
        if (!el || !deviceId || typeof el.setSinkId !== "function") return;
        try {
            await el.setSinkId(deviceId);
        } catch (_) {}
    }

    async function setInputDevice(deviceId) {
        const prefs = loadAudioPrefs();
        prefs.inputDeviceId = deviceId || "";
        saveAudioPrefs(prefs);
        if (room && room.localParticipant) {
            try {
                await publishProcessedMic(prefs);
                applyInstantMicMute(isMuted);
            } catch (_) {
                if (typeof room.switchActiveDevice === "function" && deviceId) {
                    await room.switchActiveDevice("audioinput", deviceId);
                }
            }
        }
    }

    async function setOutputDevice(deviceId) {
        const prefs = loadAudioPrefs();
        prefs.outputDeviceId = deviceId || "";
        saveAudioPrefs(prefs);
        const els = document.querySelectorAll("audio[data-voices-audio]");
        for (const el of els) {
            await applyOutputDeviceToElement(el, prefs.outputDeviceId);
        }
        if (micTestState && micTestState.audioEl) {
            await applyOutputDeviceToElement(micTestState.audioEl, prefs.outputDeviceId);
        }
    }

    function setConnectionQualityListener(cb) {
        qualityCallback = typeof cb === "function" ? cb : null;
    }

    function stopMicTest() {
        if (!micTestState) return;
        try {
            if (micTestState.rafId) cancelAnimationFrame(micTestState.rafId);
            if (micTestState.proc) {
                if (micTestState.proc.timerId) clearInterval(micTestState.proc.timerId);
                if (micTestState.proc.rawStream) {
                    micTestState.proc.rawStream.getTracks().forEach((t) => t.stop());
                }
                if (micTestState.proc.destStream) {
                    micTestState.proc.destStream.getTracks().forEach((t) => t.stop());
                }
                if (micTestState.proc.ctx) {
                    micTestState.proc.ctx.close().catch(() => {});
                }
            }
            if (micTestState.audioEl) {
                micTestState.audioEl.srcObject = null;
                micTestState.audioEl.remove();
            }
        } catch (_) {}
        micTestState = null;
    }

    async function startMicTest(onLevel) {
        stopMicTest();
        if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
            throw new Error("Mikrofon testi desteklenmiyor");
        }
        const prefs = loadAudioPrefs();
        const proc = await createProcessedMic(prefs);

        let outGain = null;
        let outStream = proc.destStream;
        if (proc.ctx) {
            const outDest = proc.ctx.createMediaStreamDestination();
            outGain = proc.ctx.createGain();
            outGain.gain.value = isDeafened ? 0 : (prefs.masterVolume / 100);
            const loopSrc = proc.ctx.createMediaStreamSource(proc.destStream);
            loopSrc.connect(outGain);
            outGain.connect(outDest);
            outStream = outDest.stream;
        }

        const audioEl = document.createElement("audio");
        audioEl.autoplay = true;
        audioEl.playsInline = true;
        audioEl.srcObject = outStream;
        audioEl.dataset.voicesMicTest = "1";
        document.body.appendChild(audioEl);
        await applyOutputDeviceToElement(audioEl, prefs.outputDeviceId);
        if (typeof audioEl.play === "function") {
            audioEl.play().catch(() => {});
        }

        const state = {
            proc,
            ctx: proc.ctx,
            micGain: proc.micGain,
            outGain,
            gateThresholdPct: proc.gateThresholdPct,
            audioEl,
            rafId: 0,
        };
        micTestState = state;

        const tick = () => {
            if (micTestState !== state) return;
            if (proc.analyser && proc.dataArray && typeof onLevel === "function") {
                proc.analyser.getByteTimeDomainData(proc.dataArray);
                let sum = 0;
                for (let i = 0; i < proc.dataArray.length; i++) {
                    const v = (proc.dataArray[i] - 128) / 128;
                    sum += v * v;
                }
                const rms = Math.sqrt(sum / proc.dataArray.length);
                const pct = Math.min(100, Math.round(rms * 280));
                onLevel(pct);
            }
            state.rafId = requestAnimationFrame(tick);
        };
        state.rafId = requestAnimationFrame(tick);
        return true;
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
        const prefs = loadAudioPrefs();
        const effective = Math.max(0, Math.min(4.0, vol * (prefs.masterVolume / 100)));
        if (effective > 1.0) {
            const gain = ensureGainNode(entry);
            if (gain) {
                gain.gain.value = isDeafened ? 0 : effective;
                return;
            }
        }
        if (entry.gainNode) {
            entry.gainNode.gain.value = isDeafened ? 0 : effective;
        } else if (entry.el) {
            entry.el.volume = isDeafened ? 0 : Math.max(0, Math.min(1.0, effective));
        }
    }

    function applyAllParticipantVolumes() {
        participantAudioNodes.forEach((_entry, uid) => {
            applyVolumeToNode(uid, getUserVolume(uid));
        });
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

        const isHighQuality = prefs.audioQuality !== "speech";
        room = new LivekitClient.Room({
            adaptiveStream: false,
            dynacast: false,
            disconnectOnPageLeave: true,
            stopLocalTrackOnUnpublish: false,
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
                audioPreset: isHighQuality
                    ? { maxBitrate: 64000 }
                    : (LivekitClient.AudioPresets ? LivekitClient.AudioPresets.speech : { maxBitrate: 32000 }),
                dtx: false,
                red: true,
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
                const effective = Math.max(0, Math.min(4.0, vol * (loadAudioPrefs().masterVolume / 100)));
                const el = track.attach();
                el.autoplay = true;
                el.playsInline = true;
                el.muted = isDeafened;
                el.volume = isDeafened ? 0 : Math.max(0, Math.min(1.0, effective));
                el.dataset.voicesAudio = "1";
                if (uid) el.dataset.voicesUser = uid;

                const entry = { el, gainNode: null };
                if (uid) {
                    participantAudioNodes.set(uid, entry);
                }
                if (effective > 1.0) {
                    const gain = ensureGainNode(entry);
                    if (gain) {
                        gain.gain.value = isDeafened ? 0 : effective;
                    }
                }

                document.body.appendChild(el);
                applyOutputDeviceToElement(el, prefs.outputDeviceId);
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

        room.on(LivekitClient.RoomEvent.ConnectionQualityChanged, (quality, participant) => {
            if (typeof qualityCallback === "function" && room && room.localParticipant && participant && participant.identity === room.localParticipant.identity) {
                const label =
                    quality === LivekitClient.ConnectionQuality.Excellent ? "Mükemmel" :
                    quality === LivekitClient.ConnectionQuality.Good ? "İyi" :
                    quality === LivekitClient.ConnectionQuality.Poor ? "Zayıf" : "Bilinmiyor";
                qualityCallback(label);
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
        try {
            await publishProcessedMic(prefs);
        } catch (_) {
            await room.localParticipant.setMicrophoneEnabled(true);
        }
        applyInstantMicMute(isMuted);
        if (window.VoicesAudioFX) window.VoicesAudioFX.playJoin();
        return true;
    }

    async function publishProcessedMic(prefs) {
        if (!room || !room.localParticipant) return;
        const LivekitClient = window.LivekitClient;
        const pubs = room.localParticipant.audioTrackPublications;
        if (pubs && typeof pubs.forEach === "function") {
            const toRemove = [];
            pubs.forEach((pub) => {
                if (pub && pub.track) toRemove.push(pub.track);
            });
            for (const tr of toRemove) {
                try {
                    await room.localParticipant.unpublishTrack(tr, false);
                } catch (_) {}
            }
        }
        stopMicProcessor();
        micProcessor = await createProcessedMic(prefs);
        const isHighQuality = prefs.audioQuality !== "speech";
        await room.localParticipant.publishTrack(micProcessor.track, {
            name: "microphone",
            source: LivekitClient && LivekitClient.Track ? LivekitClient.Track.Source.Microphone : undefined,
            dtx: false,
            red: true,
            audioPreset: isHighQuality
                ? { maxBitrate: 64000 }
                : (LivekitClient && LivekitClient.AudioPresets ? LivekitClient.AudioPresets.speech : { maxBitrate: 32000 }),
        });
    }

    function applyInstantMicMute(muted) {
        if (!room || !room.localParticipant) return false;
        let applied = false;
        const pubs = room.localParticipant.audioTrackPublications;
        if (pubs && typeof pubs.forEach === "function") {
            pubs.forEach((pub) => {
                if (pub && pub.track && pub.track.mediaStreamTrack) {
                    pub.track.mediaStreamTrack.enabled = !muted;
                    applied = true;
                }
            });
        }
        return applied;
    }

    async function leave() {
        const hadRoom = !!room;
        stopMicProcessor();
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
            if (!applyInstantMicMute(isMuted)) {
                await room.localParticipant.setMicrophoneEnabled(!isMuted);
            }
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
        applyAllParticipantVolumes();
    }

    return {
        join,
        leave,
        setMuted,
        setDeafened,
        setUserVolume,
        getUserVolume,
        setMicVolume,
        setMasterVolume,
        setNoiseGate,
        listAudioInputs,
        listAudioOutputs,
        setInputDevice,
        setOutputDevice,
        getAudioPrefs,
        setAudioPrefs,
        setPttListener,
        setConnectionQualityListener,
        startMicTest,
        stopMicTest,
    };
})();
