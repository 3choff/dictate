/**
 * RecordingSession
 * Unified lifecycle manager for audio capture and transcription
 * Encapsulates AudioCaptureManager, Provider, and Visualizer
 */

export class RecordingSession {
    constructor(provider, audioCaptureManager, visualizer, compositionOwner = null) {
        this.provider = provider;
        this.compositionOwner = compositionOwner;
        this.audioCaptureManager = audioCaptureManager;
        this.visualizer = visualizer;
        this.isActive = false;
        this.startup = null;
        this.capture = null;
        this.started = false;
        this.stopped = false;
    }

    /**
     * Start the recording session
     * Coordinates provider and audio capture startup
     */
    async start(previous = null, prepare = async () => {}) {
        if (this.startup) return this.startup;
        this.startup = this.startProvider(previous, prepare);
        await this.startup;
        this.isActive = !this.stopped;
    }

    async startProvider(previous, prepare) {
        if (!previous) {
            await prepare();
            if (this.stopped) return;
            await this.provider.start(this.audioCaptureManager, this.visualizer);
            this.started = true;
            return;
        }

        // A previous final may still own the text field. Capture immediately
        // after it releases the mic and hand off the audio in order.
        const chunks = [];
        let receive = (samples, rate) => chunks.push([samples, rate]);
        this.capture = previous.released.then(async () => {
            if (this.stopped) return;
            const audio = this.audioCaptureManager;
            const context = await audio.start((samples, rate) => receive(samples, rate));
            if (!this.stopped) {
                this.visualizer.connect(context, audio.getSourceNode());
                this.visualizer.start();
            }
            return context;
        });
        const context = await this.capture;
        await previous.finished;
        if (this.stopped && !chunks.length) return;
        await prepare();
        const capture = {
            start: async callback => {
                // Worklet frames continue to append during replay.
                for (const chunk of chunks) await callback(...chunk);
                chunks.length = 0;
                receive = callback;
                return context;
            },
            getSourceNode: () => this.audioCaptureManager.getSourceNode()
        };
        // The visualizer is already connected, or a later session now owns it.
        await this.provider.start(capture, { connect() {}, start() {} });
        this.started = true;
    }

    async releaseCapture() {
        this.stopped = true;
        // A buffered session can release the mic before its provider starts.
        try {
            await (this.capture || this.startup);
        } catch {
            // A failed startup may still have resources to close.
        }
        this.isActive = false;
        this.visualizer.stop();
        await this.audioCaptureManager.stop();
    }

    async stop() {
        await this.releaseCapture();
        await this.finish();
    }

    async finish() {
        try {
            await this.startup;
        } finally {
            if (this.provider.active) await this.provider.stop();
        }
    }

    /**
     * Complete cleanup - release microphone
     * Call this on app shutdown or when mic won't be needed soon
     */
    async cleanup() {
        console.log('[Session] Cleaning up...');
        
        await this.stop();
        
        if (this.audioCaptureManager) {
            try {
                await this.audioCaptureManager.cleanup();
            } catch (error) {
                console.error('[Session] Error during cleanup:', error);
            }
        }
        
        console.log('[Session] Cleanup complete');
    }

    /**
     * Check if session is currently active
     */
    get active() {
        return this.isActive;
    }

    /**
     * Get provider type ('batch' or 'streaming')
     */
    getProviderType() {
        return this.provider?.getType();
    }

    /**
     * Get provider name
     */
    getProviderName() {
        return this.provider?.getName();
    }
}
