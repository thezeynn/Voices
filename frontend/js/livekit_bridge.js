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
        requestAttention: () => invoke("win_request_attention"),
        startDragging: () => invoke("win_start_dragging"),
        startResize: (direction) => invoke("win_start_resize", { direction }),
        openExternal: (url) => {
            if (window.__TAURI__ || window.__TAURI_INTERNALS__) {
                return invoke("open_external", { url });
            }
            window.open(url, "_blank", "noopener,noreferrer");
            return Promise.resolve();
        },
        isAutostartLaunch: () => {
            if (window.__TAURI__ || window.__TAURI_INTERNALS__) {
                return invoke("is_autostart_launch").catch(() => false);
            }
            return Promise.resolve(false);
        },
        getAutostartEnabled: () => {
            if (window.__TAURI__ || window.__TAURI_INTERNALS__) {
                return invoke("get_autostart_enabled").catch(() => false);
            }
            return Promise.resolve(false);
        },
        setAutostartEnabled: (enabled) => {
            if (window.__TAURI__ || window.__TAURI_INTERNALS__) {
                return invoke("set_autostart_enabled", { enabled });
            }
            return Promise.resolve();
        },
    };
})();

// Block browser accelerator keys (F1-F12 panels, Ctrl+F/P/R/S/U, etc.) and Tab focus jumping
document.addEventListener("keydown", function (e) {
    if (e.key === "Tab") {
        // Prevent browser focus traversal across buttons/controls without stopping
        // propagation so in-app handlers (e.g. @mention autocomplete) still work.
        e.preventDefault();
        return;
    }

    const ctrlOrMeta = e.ctrlKey || e.metaKey;
    const keyLower = (e.key || "").toLowerCase();

    const isBlockedFunctionKey =
        e.key === "F1" ||
        e.key === "F3" ||
        e.key === "F5" ||
        e.key === "F6" ||
        e.key === "F7" ||
        e.key === "F10" ||
        e.key === "F11" ||
        e.key === "F12";

    const isBlockedCtrlShortcut =
        ctrlOrMeta &&
        (keyLower === "f" ||
            keyLower === "g" ||
            keyLower === "h" ||
            keyLower === "j" ||
            keyLower === "o" ||
            keyLower === "p" ||
            keyLower === "r" ||
            keyLower === "s" ||
            keyLower === "u" ||
            (e.shiftKey && (keyLower === "i" || keyLower === "j" || keyLower === "c")));

    const isBlockedNavShortcut =
        (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) ||
        e.key === "BrowserBack" ||
        e.key === "BrowserForward";

    if (isBlockedFunctionKey || isBlockedCtrlShortcut || isBlockedNavShortcut) {
        e.preventDefault();
        e.stopPropagation();
    }
}, true);

// UI helpers for scrolling and file downloads
window.VoicesUI = {
    scrollToBottom: function (el) {
        if (!el) return;
        el.scrollTop = el.scrollHeight;
    },
    scrollToBottomIfNear: function (el) {
        if (!el) return;
        const isColReverse = getComputedStyle(el).flexDirection === "column-reverse";
        const distFromBottom = isColReverse
            ? Math.abs(el.scrollTop)
            : (el.scrollHeight - el.scrollTop - el.clientHeight);
        if (distFromBottom < 140) {
            el.scrollTop = el.scrollHeight;
        }
    },
    isScrolledUp: function (el) {
        if (!el) return false;
        const isColReverse = getComputedStyle(el).flexDirection === "column-reverse";
        const distFromBottom = isColReverse
            ? Math.abs(el.scrollTop)
            : (el.scrollHeight - el.scrollTop - el.clientHeight);
        return distFromBottom > 180;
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
        playMention: function () {
            tone(783.99, 0.0, 0.11, 0.15);
            tone(1046.50, 0.09, 0.18, 0.16);
        },
        playPoke: function () {
            // Attention-grabbing TeamSpeak-style poke alert chime
            tone(880.0, 0.0, 0.09, 0.24);
            tone(1174.66, 0.09, 0.10, 0.26);
            tone(880.0, 0.21, 0.09, 0.24);
            tone(1318.51, 0.30, 0.22, 0.28);
        },
        playStartup: function () {
            if (window.__voicesStartupPlayed) return;
            window.__voicesStartupPlayed = true;
            const run = () => {
                try {
                    const audio = new Audio("/assets/startup.mp3");
                    audio.volume = 0.85;
                    const p = audio.play();
                    if (p && typeof p.catch === "function") {
                        p.catch(() => {
                            const unlock = () => {
                                window.removeEventListener("pointerdown", unlock, true);
                                window.removeEventListener("keydown", unlock, true);
                                try {
                                    audio.currentTime = 0;
                                    audio.play().catch(() => {});
                                } catch (_) {}
                            };
                            window.addEventListener("pointerdown", unlock, true);
                            window.addEventListener("keydown", unlock, true);
                        });
                    }
                } catch (_) {}
            };
            if (window.VoicesWindow && typeof window.VoicesWindow.isAutostartLaunch === "function") {
                window.VoicesWindow.isAutostartLaunch().then((silent) => {
                    if (!silent) run();
                }).catch(() => run());
            } else {
                run();
            }
        },
    };
})();

// Real-time multi-provider audio bridge for Voices (LiveKit + Agora + Daily.co)
window.VoicesVoice = (function () {
    let room = null;
    let activeProvider = null;
    let agoraSession = null;
    let dailyCall = null;
    let joinGen = 0;
    let isMuted = false;
    let isDeafened = false;
    let audioCtx = null;
    const participantAudioNodes = new Map();
    let pttEnabled = false;
    let pttKey = "Space";
    let pttCallback = null;
    let pttActiveDown = false;
    let qualityCallback = null;
    let disconnectCallback = null;
    let intentionalLeave = false;
    let micTestState = null;
    let micProcessor = null;

    function isVoiceConnected() {
        return !!(room || agoraSession || dailyCall);
    }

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
                noiseGateThreshold: Number.isFinite(gate) ? Math.max(0, Math.min(100, gate)) : 15,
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
                noiseGateThreshold: 15,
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
            if (micProcessor.ctx) {
                micProcessor.micGain.gain.setTargetAtTime(prefs.micVolume / 100, micProcessor.ctx.currentTime, 0.015);
            }
            micProcessor.gateThresholdPct = prefs.noiseGateThreshold;
            if (micProcessor.workletNode) {
                try {
                    micProcessor.workletNode.port.postMessage({
                        thresholdPct: prefs.noiseGateThreshold,
                        muted: isMuted,
                    });
                } catch (_) {}
            }
        }
        if (micTestState && micTestState.micGain) {
            micTestState.micGain.gain.setTargetAtTime(prefs.micVolume / 100, micTestState.ctx.currentTime, 0.015);
            if (micTestState.proc) {
                micTestState.proc.gateThresholdPct = prefs.noiseGateThreshold;
                if (micTestState.proc.workletNode) {
                    try {
                        micTestState.proc.workletNode.port.postMessage({
                            thresholdPct: prefs.noiseGateThreshold,
                            muted: false,
                        });
                    } catch (_) {}
                }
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
            if (micProcessor.workletNode) {
                try { micProcessor.workletNode.disconnect(); } catch (_) {}
            }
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

    async function createProcessedMic(prefs, options) {
        const opts = options || {};
        const useAec = opts.echoCancellation !== undefined ? !!opts.echoCancellation : true;
        const onSpeakingChange = typeof opts.onSpeakingChange === "function" ? opts.onSpeakingChange : null;

        const rawStream = await navigator.mediaDevices.getUserMedia({
            audio: {
                deviceId: prefs.inputDeviceId ? { exact: prefs.inputDeviceId } : undefined,
                echoCancellation: useAec,
                noiseSuppression: prefs.noiseSuppression,
                autoGainControl: false,
                channelCount: 1,
                sampleRate: 48000,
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
                workletNode: null,
                analyser: null,
                dataArray: null,
                timerId: null,
                gateThresholdPct: prefs.noiseGateThreshold,
                gateOpen: true,
                onSpeakingChange,
            };
        }

        const ctx = new AC({ latencyHint: "interactive", sampleRate: 48000 });
        if (ctx.state === "suspended") {
            await ctx.resume().catch(() => {});
        }
        const src = ctx.createMediaStreamSource(rawStream);

        // 1. Gentle high-pass filter (~85 Hz) removes desk rumble and breath pops while keeping voice body
        const highpass = ctx.createBiquadFilter();
        highpass.type = "highpass";
        highpass.frequency.value = 85;
        highpass.Q.value = 0.707;

        // 2. Subtle vocal presence boost (~2.6 kHz) for crisp speech clarity
        const presence = ctx.createBiquadFilter();
        presence.type = "peaking";
        presence.frequency.value = 2600;
        presence.Q.value = 1.0;
        presence.gain.value = 1.8;

        // 3. Wideband low-pass (~16 kHz) preserves full-band Opus clarity while trimming ultrasonic hiss
        const lowpass = ctx.createBiquadFilter();
        lowpass.type = "lowpass";
        lowpass.frequency.value = 16000;
        lowpass.Q.value = 0.707;

        const micGain = ctx.createGain();
        micGain.gain.value = prefs.micVolume / 100;

        // Analyser for mic test meter UI (512 FFT)
        const analyser = ctx.createAnalyser();
        analyser.fftSize = 512;
        analyser.smoothingTimeConstant = 0.35;
        const freqData = new Uint8Array(analyser.frequencyBinCount);
        const timeData = new Uint8Array(analyser.frequencyBinCount);

        // Transparent soft-leveler compressor (avoids noise-floor pumping)
        const compressor = ctx.createDynamicsCompressor();
        compressor.threshold.value = -14;
        compressor.knee.value = 12;
        compressor.ratio.value = 2.0;
        compressor.attack.value = 0.008;
        compressor.release.value = 0.16;

        const dest = ctx.createMediaStreamDestination();
        src.connect(highpass);
        highpass.connect(presence);
        presence.connect(lowpass);
        lowpass.connect(micGain);
        micGain.connect(analyser);

        const proc = {
            rawStream,
            destStream: dest.stream,
            track: dest.stream.getAudioTracks()[0],
            ctx,
            micGain,
            gateGain: null,
            workletNode: null,
            analyser,
            dataArray: timeData,
            timerId: null,
            gateThresholdPct: prefs.noiseGateThreshold,
            gateOpen: prefs.noiseGateThreshold <= 0,
            ignoreMute: !!opts.ignoreMute,
            onSpeakingChange,
        };

        // Try AudioWorklet-based 35ms lookahead noise gate (runs on audio thread, zero word-start clipping)
        let workletReady = false;
        if (ctx.audioWorklet && typeof AudioWorkletNode === "function") {
            const gateWorkletCode = `
                class VoicesLookaheadGate extends AudioWorkletProcessor {
                    constructor(options) {
                        super();
                        const sr = sampleRate || 48000;
                        this.lookaheadLen = Math.max(128, Math.round(sr * 0.035)); // 35ms ring buffer
                        this.ring = new Float32Array(this.lookaheadLen);
                        this.writeIdx = 0;
                        this.thresholdPct = (options.processorOptions && options.processorOptions.thresholdPct) || 0;
                        this.muted = !!(options.processorOptions && options.processorOptions.muted);
                        this.gain = this.thresholdPct <= 0 ? 1.0 : 0.0;
                        this.gateOpen = this.thresholdPct <= 0;
                        this.holdSamples = Math.round(sr * 0.35); // 350ms hang time prevents mid-word chopping
                        this.holdCounter = 0;
                        this.attackCoeff = Math.exp(-1 / (sr * 0.005));  // 5ms smooth open
                        this.releaseCoeff = Math.exp(-1 / (sr * 0.080)); // 80ms smooth close
                        this.lastReported = false;
                        this.port.onmessage = (e) => {
                            if (!e.data) return;
                            if (typeof e.data.thresholdPct === "number") {
                                this.thresholdPct = Math.max(0, Math.min(100, e.data.thresholdPct));
                            }
                            if (typeof e.data.muted === "boolean") {
                                this.muted = e.data.muted;
                            }
                        };
                    }
                    process(inputs, outputs) {
                        const input = inputs[0] && inputs[0][0];
                        const output = outputs[0] && outputs[0][0];
                        if (!output) return true;
                        const n = output.length;
                        if (!input || this.muted) {
                            output.fill(0);
                            if (this.muted && this.lastReported) {
                                this.lastReported = false;
                                this.gateOpen = false;
                                this.port.postMessage({ speaking: false });
                            }
                            return true;
                        }

                        // Compute block RMS + peak on incoming audio
                        let sumSq = 0;
                        let peak = 0;
                        for (let i = 0; i < n; i++) {
                            const s = input[i];
                            sumSq += s * s;
                            const a = s < 0 ? -s : s;
                            if (a > peak) peak = a;
                        }
                        const rms = Math.sqrt(sumSq / n);
                        const level = rms * 0.7 + peak * 0.3;

                        if (this.thresholdPct <= 0) {
                            // Gate disabled: pass through with zero lookahead delay
                            for (let i = 0; i < n; i++) {
                                output[i] = input[i];
                            }
                            const speakingNow = level > 0.012;
                            if (speakingNow !== this.lastReported) {
                                this.lastReported = speakingNow;
                                this.port.postMessage({ speaking: speakingNow });
                            }
                            return true;
                        }

                        // Map 0..100 thresholdPct to amplitude threshold (~0.004 to ~0.065)
                        const openThresh = 0.004 + (this.thresholdPct / 100) * 0.06;
                        const closeThresh = openThresh * 0.55;

                        if (level >= openThresh) {
                            this.gateOpen = true;
                            this.holdCounter = this.holdSamples;
                        } else if (this.gateOpen) {
                            if (level >= closeThresh) {
                                this.holdCounter = this.holdSamples;
                            } else if (this.holdCounter > 0) {
                                this.holdCounter -= n;
                            } else {
                                this.gateOpen = false;
                            }
                        }

                        if (this.gateOpen !== this.lastReported) {
                            this.lastReported = this.gateOpen;
                            this.port.postMessage({ speaking: this.gateOpen });
                        }

                        const target = this.gateOpen ? 1.0 : 0.0;
                        for (let i = 0; i < n; i++) {
                            const delayed = this.ring[this.writeIdx];
                            this.ring[this.writeIdx] = input[i];
                            this.writeIdx = (this.writeIdx + 1) % this.lookaheadLen;
                            const coeff = target > this.gain ? this.attackCoeff : this.releaseCoeff;
                            this.gain = target + coeff * (this.gain - target);
                            output[i] = delayed * this.gain;
                        }
                        return true;
                    }
                }
                registerProcessor("voices-lookahead-gate", VoicesLookaheadGate);
            `;
            const blob = new Blob([gateWorkletCode], { type: "application/javascript" });
            const blobUrl = URL.createObjectURL(blob);
            try {
                await ctx.audioWorklet.addModule(blobUrl);
                const gateNode = new AudioWorkletNode(ctx, "voices-lookahead-gate", {
                    numberOfInputs: 1,
                    numberOfOutputs: 1,
                    outputChannelCount: [1],
                    processorOptions: {
                        thresholdPct: prefs.noiseGateThreshold,
                        muted: isMuted && !opts.ignoreMute,
                    },
                });
                gateNode.port.onmessage = (ev) => {
                    if (ev.data && typeof ev.data.speaking === "boolean") {
                        proc.gateOpen = ev.data.speaking;
                        if (proc.onSpeakingChange) {
                            proc.onSpeakingChange(ev.data.speaking);
                        }
                    }
                };
                micGain.connect(gateNode);
                gateNode.connect(compressor);
                compressor.connect(dest);
                proc.workletNode = gateNode;
                workletReady = true;
            } catch (_) {
                workletReady = false;
            } finally {
                URL.revokeObjectURL(blobUrl);
            }
        }

        if (!workletReady) {
            const gateGain = ctx.createGain();
            gateGain.gain.value = prefs.noiseGateThreshold <= 0 ? 1.0 : 0.0;
            proc.gateGain = gateGain;
            micGain.connect(gateGain);
            gateGain.connect(compressor);
            compressor.connect(dest);

            const binHz = (ctx.sampleRate || 48000) / analyser.fftSize;
            const voiceMinBin = Math.max(1, Math.floor(220 / binHz));
            const voiceMaxBin = Math.min(freqData.length - 1, Math.ceil(3200 / binHz));
            let lastSpeechAt = 0;
            let lastReportedSpeaking = false;

            proc.timerId = setInterval(() => {
                if (!proc.ctx || proc.ctx.state === "closed") return;
                if (isMuted && !opts.ignoreMute) {
                    if (proc.gateOpen) {
                        proc.gateOpen = false;
                        gateGain.gain.setTargetAtTime(0.0, ctx.currentTime, 0.02);
                    }
                    if (lastReportedSpeaking && proc.onSpeakingChange) {
                        lastReportedSpeaking = false;
                        proc.onSpeakingChange(false);
                    }
                    return;
                }

                const thresholdPct = Number(proc.gateThresholdPct) || 0;
                analyser.getByteFrequencyData(freqData);
                let voiceSum = 0;
                let voicePeak = 0;
                for (let i = voiceMinBin; i <= voiceMaxBin; i++) {
                    const v = freqData[i];
                    voiceSum += v;
                    if (v > voicePeak) voicePeak = v;
                }
                const voiceAvg = voiceSum / Math.max(1, voiceMaxBin - voiceMinBin + 1);

                if (thresholdPct <= 0) {
                    if (!proc.gateOpen) {
                        proc.gateOpen = true;
                        gateGain.gain.setTargetAtTime(1.0, ctx.currentTime, 0.01);
                    }
                    const speakingNow = voiceAvg > 12;
                    if (speakingNow !== lastReportedSpeaking && proc.onSpeakingChange) {
                        lastReportedSpeaking = speakingNow;
                        proc.onSpeakingChange(speakingNow);
                    }
                    return;
                }

                const speechScore = (voiceAvg * 0.72 + voicePeak * 0.28) * (100 / 255);
                const openThreshold = Math.max(10, thresholdPct * 1.2);
                const closeThreshold = openThreshold * 0.55;
                const now = performance.now();

                if (speechScore >= openThreshold) {
                    lastSpeechAt = now;
                    if (!proc.gateOpen) {
                        proc.gateOpen = true;
                        gateGain.gain.setTargetAtTime(1.0, ctx.currentTime, 0.005);
                    }
                } else if (proc.gateOpen) {
                    if (speechScore >= closeThreshold) {
                        lastSpeechAt = now;
                    } else if (now - lastSpeechAt > 350) {
                        proc.gateOpen = false;
                        gateGain.gain.setTargetAtTime(0.0, ctx.currentTime, 0.045);
                    }
                }

                if (proc.onSpeakingChange && proc.gateOpen !== lastReportedSpeaking) {
                    lastReportedSpeaking = proc.gateOpen;
                    proc.onSpeakingChange(proc.gateOpen);
                }
            }, 15);
        }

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
        if (activeProvider === "livekit" && room && room.localParticipant) {
            try {
                await publishProcessedMic(prefs);
                applyInstantMicMute(isMuted);
            } catch (_) {
                if (typeof room.switchActiveDevice === "function" && deviceId) {
                    await room.switchActiveDevice("audioinput", deviceId);
                }
            }
        } else if (activeProvider === "agora" && agoraSession) {
            try {
                const prevCb = micProcessor ? micProcessor.onSpeakingChange : null;
                stopMicProcessor();
                micProcessor = await createProcessedMic(prefs, {
                    echoCancellation: true,
                    onSpeakingChange: prevCb,
                });
                if (agoraSession.localTrack && typeof agoraSession.localTrack.replaceTrack === "function") {
                    await agoraSession.localTrack.replaceTrack(micProcessor.track, true);
                }
                applyInstantMicMute(isMuted);
            } catch (_) {}
        } else if (activeProvider === "daily" && dailyCall) {
            try {
                const prevCb = micProcessor ? micProcessor.onSpeakingChange : null;
                stopMicProcessor();
                micProcessor = await createProcessedMic(prefs, {
                    echoCancellation: true,
                    onSpeakingChange: prevCb,
                });
                await dailyCall.setInputDevicesAsync({ audioSource: micProcessor.track });
                applyInstantMicMute(isMuted);
            } catch (_) {}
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

    function setDisconnectListener(cb) {
        disconnectCallback = typeof cb === "function" ? cb : null;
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
        // Use the exact same DSP + noise gate pipeline as live voice chat (with AEC off for loopback)
        const proc = await createProcessedMic(prefs, { echoCancellation: false, ignoreMute: true });
        let outGain = null;
        let outStream = proc.destStream;

        if (proc.ctx && proc.track) {
            outGain = proc.ctx.createGain();
            outGain.gain.value = isDeafened ? 0 : (prefs.masterVolume / 100);
            const loopbackSrc = proc.ctx.createMediaStreamSource(proc.destStream);
            const outDest = proc.ctx.createMediaStreamDestination();
            loopbackSrc.connect(outGain);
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
            audioEl,
            rafId: 0,
        };
        micTestState = state;

        const tick = () => {
            if (micTestState !== state) return;
            if (proc.analyser && proc.dataArray && typeof onLevel === "function") {
                if (!proc.gateOpen) {
                    onLevel(0);
                } else {
                    proc.analyser.getByteTimeDomainData(proc.dataArray);
                    let sum = 0;
                    for (let i = 0; i < proc.dataArray.length; i++) {
                        const v = (proc.dataArray[i] - 128) / 128;
                        sum += v * v;
                    }
                    const rms = Math.sqrt(sum / proc.dataArray.length);
                    const pct = Math.min(100, Math.round(rms * 350));
                    onLevel(pct);
                }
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
        if (!pttEnabled || !isVoiceConnected() || pttActiveDown) return;
        if (isTypingTarget(e.target)) return;
        if (e.code === pttKey) {
            e.preventDefault();
            pttActiveDown = true;
            setMuted(false).catch(() => {});
            if (typeof pttCallback === "function") pttCallback(false);
        }
    }, true);

    window.addEventListener("keyup", (e) => {
        if (!pttEnabled || !isVoiceConnected() || !pttActiveDown) return;
        if (e.code === pttKey) {
            e.preventDefault();
            pttActiveDown = false;
            setMuted(true).catch(() => {});
            if (typeof pttCallback === "function") pttCallback(true);
        }
    }, true);

    window.addEventListener("blur", () => {
        if (pttEnabled && isVoiceConnected() && pttActiveDown) {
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
            if (!ctx || !entry.mediaStreamTrack) return null;
            const stream = new MediaStream([entry.mediaStreamTrack]);
            const src = ctx.createMediaStreamSource(stream);
            const gain = ctx.createGain();
            src.connect(gain);
            gain.connect(ctx.destination);
            if (entry.el) {
                entry.el.muted = true;
                entry.el.volume = 0;
            }
            entry.sourceNode = src;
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
        // Only route through WebAudio GainNode when boosting > 100%; otherwise play directly
        // through <audio> for zero extra latency and cleaner hardware AEC reference tracking.
        const gain = entry.gainNode || (effective > 1.0 ? ensureGainNode(entry) : null);
        if (gain) {
            const ctx = getAudioCtx();
            if (ctx) {
                gain.gain.setTargetAtTime(isDeafened ? 0 : effective, ctx.currentTime, 0.015);
            } else {
                gain.gain.value = isDeafened ? 0 : effective;
            }
            return;
        }
        if (entry.el) {
            entry.el.muted = isDeafened;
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

    function attachRemoteAudioTrack(uid, mediaStreamTrack, attachedEl) {
        const prefs = loadAudioPrefs();
        const vol = getUserVolume(uid);
        const effective = Math.max(0, Math.min(4.0, vol * (prefs.masterVolume / 100)));
        const el = attachedEl || document.createElement("audio");
        if (!attachedEl && mediaStreamTrack) {
            el.srcObject = new MediaStream([mediaStreamTrack]);
        }
        el.autoplay = true;
        el.playsInline = true;
        el.dataset.voicesAudio = "1";
        if (uid) el.dataset.voicesUser = uid;

        const entry = {
            el,
            mediaStreamTrack: mediaStreamTrack || null,
            sourceNode: null,
            gainNode: null,
        };
        if (uid) {
            detachRemoteAudioTrack(uid);
            participantAudioNodes.set(uid, entry);
        }

        const gain = effective > 1.0 ? ensureGainNode(entry) : null;
        if (gain) {
            const ctx = getAudioCtx();
            if (ctx) {
                gain.gain.setValueAtTime(isDeafened ? 0 : effective, ctx.currentTime);
            } else {
                gain.gain.value = isDeafened ? 0 : effective;
            }
        } else {
            el.muted = isDeafened;
            el.volume = isDeafened ? 0 : Math.max(0, Math.min(1.0, effective));
        }

        document.body.appendChild(el);
        applyOutputDeviceToElement(el, prefs.outputDeviceId);
        if (typeof el.play === "function") {
            el.play().catch(() => {});
        }
    }

    function detachRemoteAudioTrack(uid) {
        if (!uid) return;
        const entry = participantAudioNodes.get(uid);
        if (entry) {
            try {
                if (entry.sourceNode) entry.sourceNode.disconnect();
                if (entry.gainNode) entry.gainNode.disconnect();
                if (entry.el) {
                    entry.el.srcObject = null;
                    entry.el.remove();
                }
            } catch (_) {}
            participantAudioNodes.delete(uid);
        }
        document.querySelectorAll(`audio[data-voices-audio][data-voices-user="${uid}"]`).forEach((el) => {
            el.srcObject = null;
            el.remove();
        });
    }

    function cleanupMicHandle(proc) {
        if (!proc) return;
        try {
            if (proc.timerId) clearInterval(proc.timerId);
            if (proc.workletNode) {
                try { proc.workletNode.disconnect(); } catch (_) {}
            }
            if (proc.rawStream) proc.rawStream.getTracks().forEach((t) => t.stop());
            if (proc.destStream) proc.destStream.getTracks().forEach((t) => t.stop());
            if (proc.ctx) proc.ctx.close().catch(() => {});
        } catch (_) {}
    }

    async function join(provider, appId, userId, roomName, livekitUrl, token, stunUrl, turnUrl, turnUser, turnPass, onSpeakingChange) {
        const myJoinGen = ++joinGen;
        if (isVoiceConnected()) {
            await leave();
        }
        if (myJoinGen !== joinGen) {
            return false;
        }
        intentionalLeave = false;

        const prefs = loadAudioPrefs();
        pttEnabled = prefs.pttEnabled;
        pttKey = prefs.pttKey;
        if (pttEnabled) {
            isMuted = true;
        }

        const normalized = String(provider || "livekit").trim().toLowerCase();
        if (normalized === "agora") {
            return await joinAgora(myJoinGen, appId, userId, roomName, token, prefs, onSpeakingChange);
        }
        if (normalized === "daily") {
            return await joinDaily(myJoinGen, livekitUrl, token, prefs, onSpeakingChange);
        }
        return await joinLiveKit(myJoinGen, livekitUrl, token, stunUrl, turnUrl, turnUser, turnPass, prefs, onSpeakingChange);
    }

    async function joinLiveKit(myJoinGen, livekitUrl, token, stunUrl, turnUrl, turnUser, turnPass, prefs, onSpeakingChange) {
        const LivekitClient = window.LivekitClient;
        if (!LivekitClient) {
            throw new Error("LiveKit ses motoru yüklenemedi");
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

        const isHighQuality = prefs.audioQuality !== "speech";
        const nextRoom = new LivekitClient.Room({
            adaptiveStream: false,
            dynacast: false,
            disconnectOnPageLeave: true,
            stopLocalTrackOnUnpublish: false,
            audioCaptureDefaults: {
                deviceId: prefs.inputDeviceId ? { exact: prefs.inputDeviceId } : undefined,
                echoCancellation: true,
                noiseSuppression: prefs.noiseSuppression,
                autoGainControl: false,
                channelCount: 1,
                sampleRate: 48000,
                latency: 0,
            },
            publishDefaults: {
                audioPreset: isHighQuality
                    ? { maxBitrate: 96000 }
                    : (LivekitClient.AudioPresets ? LivekitClient.AudioPresets.speech : { maxBitrate: 48000 }),
                dtx: !isHighQuality,
                red: true,
            },
            rtcConfig: iceServers.length > 0 ? { iceServers } : undefined,
        });

        activeProvider = "livekit";
        room = nextRoom;
        room.on(LivekitClient.RoomEvent.TrackSubscribed, (track, _publication, participant) => {
            if (track.kind === LivekitClient.Track.Kind.Audio) {
                const uid = participant && participant.identity ? String(participant.identity) : "";
                const el = track.attach();
                attachRemoteAudioTrack(uid, track.mediaStreamTrack || null, el);
            }
        });

        room.on(LivekitClient.RoomEvent.TrackUnsubscribed, (track, _publication, participant) => {
            const uid = participant && participant.identity ? String(participant.identity) : "";
            if (uid) detachRemoteAudioTrack(uid);
            track.detach().forEach((el) => el.remove());
        });

        room.on(LivekitClient.RoomEvent.AudioPlaybackStatusChanged, () => {
            if (room && !room.canPlaybackAudio) {
                room.startAudio().catch(() => {});
            }
        });

        room.on(LivekitClient.RoomEvent.ActiveSpeakersChanged, (speakers) => {
            if (micProcessor) return;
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

        room.on(LivekitClient.RoomEvent.Disconnected, (reason) => {
            if (!intentionalLeave && myJoinGen === joinGen && room === nextRoom && typeof disconnectCallback === "function") {
                disconnectCallback("livekit", reason ? String(reason) : "disconnected");
            }
        });

        const preMicPromise = createProcessedMic(prefs, {
            echoCancellation: true,
            onSpeakingChange,
        }).catch(() => null);

        const [, preMic] = await Promise.all([
            nextRoom.connect(livekitUrl, token),
            preMicPromise,
        ]);

        if (myJoinGen !== joinGen || room !== nextRoom) {
            try { await nextRoom.disconnect(); } catch (_) {}
            cleanupMicHandle(preMic);
            return false;
        }

        if (room.localParticipant && LivekitClient.ParticipantEvent && typeof onSpeakingChange === "function") {
            room.localParticipant.on(LivekitClient.ParticipantEvent.IsSpeakingChanged, (speaking) => {
                if (!micProcessor) {
                    onSpeakingChange(!!speaking);
                }
            });
        }
        if (typeof room.startAudio === "function") {
            room.startAudio().catch(() => {});
        }
        try {
            await publishProcessedMic(prefs, preMic, onSpeakingChange);
        } catch (_) {
            await room.localParticipant.setMicrophoneEnabled(true);
            startLocalSpeakingMeter(onSpeakingChange);
        }
        applyInstantMicMute(isMuted);
        if (window.VoicesAudioFX) window.VoicesAudioFX.playJoin();
        return true;
    }

    async function joinAgora(myJoinGen, appId, userId, roomName, token, prefs, onSpeakingChange) {
        const AgoraRTC = window.AgoraRTC;
        if (!AgoraRTC) {
            throw new Error("Agora ses motoru yüklenemedi");
        }
        if (!appId) {
            throw new Error("Agora App ID yapılandırılmamış");
        }
        if (typeof AgoraRTC.setLogLevel === "function") {
            AgoraRTC.setLogLevel(3);
        }

        const client = AgoraRTC.createClient({ mode: "rtc", codec: "vp8" });
        const session = { client, localTrack: null };
        activeProvider = "agora";
        agoraSession = session;

        client.on("user-published", async (user, mediaType) => {
            if (mediaType === "audio") {
                try {
                    await client.subscribe(user, "audio");
                    const track = user.audioTrack && typeof user.audioTrack.getMediaStreamTrack === "function"
                        ? user.audioTrack.getMediaStreamTrack()
                        : null;
                    if (track) {
                        attachRemoteAudioTrack(String(user.uid), track, null);
                    } else if (user.audioTrack && typeof user.audioTrack.play === "function") {
                        user.audioTrack.play();
                    }
                } catch (_) {}
            }
        });

        client.on("user-unpublished", (user, mediaType) => {
            if (mediaType === "audio") {
                detachRemoteAudioTrack(String(user.uid));
            }
        });

        client.on("user-left", (user) => {
            detachRemoteAudioTrack(String(user.uid));
        });

        client.on("network-quality", (stats) => {
            if (typeof qualityCallback === "function" && stats) {
                const q = stats.uplinkNetworkQuality;
                const label =
                    q === 1 || q === 2 ? "Mükemmel" :
                    q === 3 ? "İyi" :
                    q >= 4 ? "Zayıf" : "Bilinmiyor";
                qualityCallback(label);
            }
        });

        client.on("connection-state-change", (curState, _prevState, reason) => {
            if (curState === "DISCONNECTED" && !intentionalLeave && myJoinGen === joinGen && agoraSession === session && typeof disconnectCallback === "function") {
                disconnectCallback("agora", reason ? String(reason) : "disconnected");
            }
        });

        const preMicPromise = createProcessedMic(prefs, {
            echoCancellation: true,
            onSpeakingChange,
        }).catch(() => null);

        const [, preMic] = await Promise.all([
            client.join(appId, roomName, token || null, userId || null),
            preMicPromise,
        ]);

        if (myJoinGen !== joinGen || agoraSession !== session) {
            try { await client.leave(); } catch (_) {}
            cleanupMicHandle(preMic);
            return false;
        }

        if (preMic && preMic.track) {
            micProcessor = preMic;
            session.localTrack = AgoraRTC.createCustomAudioTrack({
                mediaStreamTrack: preMic.track,
                encoderConfig: prefs.audioQuality === "speech" ? "speech_low_quality" : "high_quality_stereo",
            });
        } else {
            session.localTrack = await AgoraRTC.createMicrophoneAudioTrack({
                microphoneId: prefs.inputDeviceId || undefined,
                AEC: true,
                ANS: prefs.noiseSuppression,
                AGC: false,
            });
        }

        await client.publish([session.localTrack]);
        applyInstantMicMute(isMuted);
        if (window.VoicesAudioFX) window.VoicesAudioFX.playJoin();
        return true;
    }

    async function joinDaily(myJoinGen, roomUrl, token, prefs, onSpeakingChange) {
        const Daily = window.Daily || window.DailyIframe;
        if (!Daily || typeof Daily.createCallObject !== "function") {
            throw new Error("Daily ses motoru yüklenemedi");
        }
        if (!roomUrl) {
            throw new Error("Daily oda URL'si yapılandırılmamış");
        }

        const preMic = await createProcessedMic(prefs, {
            echoCancellation: true,
            onSpeakingChange,
        }).catch(() => null);

        if (myJoinGen !== joinGen) {
            cleanupMicHandle(preMic);
            return false;
        }

        const callObject = Daily.createCallObject({
            audioSource: preMic && preMic.track ? preMic.track : true,
            videoSource: false,
        });
        activeProvider = "daily";
        dailyCall = callObject;
        if (preMic) {
            micProcessor = preMic;
        }

        callObject.on("track-started", (ev) => {
            if (ev && ev.track && ev.track.kind === "audio" && ev.participant && !ev.participant.local) {
                const uid = String(ev.participant.user_id || ev.participant.session_id || "");
                attachRemoteAudioTrack(uid, ev.track, null);
            }
        });

        callObject.on("track-stopped", (ev) => {
            if (ev && ev.track && ev.track.kind === "audio" && ev.participant && !ev.participant.local) {
                const uid = String(ev.participant.user_id || ev.participant.session_id || "");
                detachRemoteAudioTrack(uid);
            }
        });

        callObject.on("participant-left", (ev) => {
            if (ev && ev.participant) {
                const uid = String(ev.participant.user_id || ev.participant.session_id || "");
                detachRemoteAudioTrack(uid);
            }
        });

        callObject.on("network-quality-change", (ev) => {
            if (typeof qualityCallback === "function" && ev) {
                const t = ev.threshold;
                const label =
                    t === "good" ? "Mükemmel" :
                    t === "low" ? "İyi" :
                    t === "very-low" ? "Zayıf" : "Bilinmiyor";
                qualityCallback(label);
            }
        });

        let dailyDisconnectFired = false;
        const fireDailyDisconnect = (reason) => {
            if (dailyDisconnectFired) return;
            if (!intentionalLeave && myJoinGen === joinGen && dailyCall === callObject && typeof disconnectCallback === "function") {
                dailyDisconnectFired = true;
                disconnectCallback("daily", reason);
            }
        };
        callObject.on("left-meeting", () => fireDailyDisconnect("left-meeting"));
        callObject.on("error", (ev) => fireDailyDisconnect(ev && ev.errorMsg ? String(ev.errorMsg) : "error"));

        await callObject.join({
            url: roomUrl,
            token: token || undefined,
            audioSource: preMic && preMic.track ? preMic.track : true,
            videoSource: false,
            startVideoOff: true,
        });

        if (myJoinGen !== joinGen || dailyCall !== callObject) {
            try { await callObject.leave(); } catch (_) {}
            try { await callObject.destroy(); } catch (_) {}
            cleanupMicHandle(preMic);
            return false;
        }

        applyInstantMicMute(isMuted);
        if (window.VoicesAudioFX) window.VoicesAudioFX.playJoin();
        return true;
    }

    let speakingMeter = null;

    function stopLocalSpeakingMeter() {
        if (!speakingMeter) return;
        try {
            if (speakingMeter.timerId) clearInterval(speakingMeter.timerId);
            if (speakingMeter.ctx) speakingMeter.ctx.close().catch(() => {});
        } catch (_) {}
        speakingMeter = null;
    }

    function startLocalSpeakingMeter(onSpeakingChange) {
        stopLocalSpeakingMeter();
        if (typeof onSpeakingChange !== "function" || !room || !room.localParticipant) return;
        const AC = window.AudioContext || window.webkitAudioContext;
        if (!AC) return;

        let localTrack = null;
        const pubs = room.localParticipant.audioTrackPublications;
        if (pubs && typeof pubs.forEach === "function") {
            pubs.forEach((pub) => {
                if (!localTrack && pub && pub.track && pub.track.mediaStreamTrack) {
                    localTrack = pub.track.mediaStreamTrack;
                }
            });
        }
        if (!localTrack) return;

        try {
            const ctx = new AC({ latencyHint: "interactive" });
            const src = ctx.createMediaStreamSource(new MediaStream([localTrack]));
            const analyser = ctx.createAnalyser();
            analyser.fftSize = 256;
            src.connect(analyser);
            const dataArray = new Uint8Array(analyser.frequencyBinCount);

            let lastSpeaking = false;
            let lastLoudAt = 0;

            const timerId = setInterval(() => {
                if (!room || isMuted || (micProcessor && !micProcessor.gateOpen)) {
                    if (lastSpeaking) {
                        lastSpeaking = false;
                        onSpeakingChange(false);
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
                const now = performance.now();
                if (rms >= 0.015) {
                    lastLoudAt = now;
                    if (!lastSpeaking) {
                        lastSpeaking = true;
                        onSpeakingChange(true);
                    }
                } else if (lastSpeaking && (now - lastLoudAt) > 250) {
                    lastSpeaking = false;
                    onSpeakingChange(false);
                }
            }, 60);

            speakingMeter = { ctx, timerId };
        } catch (_) {}
    }

    async function publishProcessedMic(prefs, preBuiltMic, onSpeakingChange) {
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
        const prevCb = micProcessor ? micProcessor.onSpeakingChange : null;
        stopMicProcessor();
        micProcessor = preBuiltMic || (await createProcessedMic(prefs, {
            echoCancellation: true,
            onSpeakingChange: onSpeakingChange || prevCb,
        }));
        const isHighQuality = prefs.audioQuality !== "speech";
        await room.localParticipant.publishTrack(micProcessor.track, {
            name: "microphone",
            source: LivekitClient && LivekitClient.Track ? LivekitClient.Track.Source.Microphone : undefined,
            dtx: !isHighQuality,
            red: true,
            audioPreset: isHighQuality
                ? { maxBitrate: 96000 }
                : (LivekitClient && LivekitClient.AudioPresets ? LivekitClient.AudioPresets.speech : { maxBitrate: 48000 }),
        });
    }

    function applyInstantMicMute(muted) {
        let applied = false;
        if (micProcessor && micProcessor.workletNode) {
            try {
                micProcessor.workletNode.port.postMessage({ muted: !!muted });
            } catch (_) {}
        }
        if (micProcessor && micProcessor.track) {
            micProcessor.track.enabled = !muted;
            applied = true;
        }
        if (activeProvider === "livekit" && room && room.localParticipant) {
            const pubs = room.localParticipant.audioTrackPublications;
            if (pubs && typeof pubs.forEach === "function") {
                pubs.forEach((pub) => {
                    if (pub && pub.track && pub.track.mediaStreamTrack) {
                        pub.track.mediaStreamTrack.enabled = !muted;
                        applied = true;
                    }
                });
            }
        } else if (activeProvider === "agora" && agoraSession && agoraSession.localTrack) {
            if (typeof agoraSession.localTrack.setEnabled === "function") {
                agoraSession.localTrack.setEnabled(!muted).catch(() => {});
            }
            applied = true;
        } else if (activeProvider === "daily" && dailyCall) {
            if (typeof dailyCall.setLocalAudio === "function") {
                dailyCall.setLocalAudio(!muted);
            }
            applied = true;
        }
        return applied;
    }

    async function leave() {
        intentionalLeave = true;
        joinGen++;
        const hadConnection = isVoiceConnected();
        const activeRoom = room;
        const activeAgora = agoraSession;
        const activeDaily = dailyCall;
        room = null;
        agoraSession = null;
        dailyCall = null;
        activeProvider = null;

        if (hadConnection && window.VoicesAudioFX) window.VoicesAudioFX.playLeave();
        stopLocalSpeakingMeter();
        stopMicProcessor();
        participantAudioNodes.forEach((entry) => {
            try {
                if (entry.sourceNode) entry.sourceNode.disconnect();
                if (entry.gainNode) entry.gainNode.disconnect();
            } catch (_) {}
        });
        participantAudioNodes.clear();
        document.querySelectorAll("audio[data-voices-audio]").forEach((el) => {
            el.srcObject = null;
            el.remove();
        });
        if (activeRoom) {
            try {
                await activeRoom.disconnect();
            } catch (_) {}
        }
        if (activeAgora) {
            try {
                if (activeAgora.localTrack) {
                    activeAgora.localTrack.stop();
                    activeAgora.localTrack.close();
                }
                await activeAgora.client.leave();
            } catch (_) {}
        }
        if (activeDaily) {
            try {
                await activeDaily.leave();
                await activeDaily.destroy();
            } catch (_) {}
        }
    }

    async function setMuted(muted) {
        let next = !!muted;
        if (isDeafened && !next) {
            next = true;
        }
        if (next !== isMuted && window.VoicesAudioFX) {
            if (next) window.VoicesAudioFX.playMute();
            else window.VoicesAudioFX.playUnmute();
        }
        isMuted = next;
        if (!applyInstantMicMute(isMuted)) {
            if (room && room.localParticipant) {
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
        setDisconnectListener,
        startMicTest,
        stopMicTest,
    };
})();

window.VoicesOverlay = (function () {
    function tauriInvoke(cmd, args) {
        if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
            return window.__TAURI__.core.invoke(cmd, args);
        }
        if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === "function") {
            return window.__TAURI_INTERNALS__.invoke(cmd, args);
        }
        return Promise.resolve(null);
    }

    return {
        update: function (active, participantsJson) {
            try {
                const participants = JSON.parse(participantsJson || "[]");
                tauriInvoke("update_voice_overlay", { active: !!active, participants }).catch(() => {});
            } catch (_) {}
        },
        listen: function (onUpdate) {
            if (window.__TAURI__ && window.__TAURI__.event && typeof window.__TAURI__.event.listen === "function") {
                window.__TAURI__.event.listen("voice-overlay-update", (ev) => {
                    try {
                        onUpdate(JSON.stringify(ev.payload || []));
                    } catch (_) {}
                }).catch(() => {});
            }
        },
        getInitial: async function () {
            try {
                const res = await tauriInvoke("get_voice_overlay_state");
                return JSON.stringify(res || []);
            } catch (_) {
                return "[]";
            }
        },
    };
})();
