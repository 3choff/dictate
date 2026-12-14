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
    }

    /**
     * Start the recording session
     * Coordinates provider and audio capture startup
     */
    async start() {
        if (this.isActive) {
            console.warn('[Session] Already active');
            return;
        }

        try {
            console.log(`[Session] Starting with provider: ${this.provider.getName()}`);
            
            // Start provider (handles both audio capture and transcription)
            this.startup = this.provider.start(this.audioCaptureManager, this.visualizer);
            await this.startup;
            
            this.isActive = true;
            console.log('[Session] Started successfully');
            
        } catch (error) {
            console.error('[Session] Failed to start:', error);
            this.isActive = false;
            throw error;
        } finally {
            this.startup = null;
        }
    }

    /**
     * Stop the recording session
     * Coordinates cleanup of provider, visualizer, and audio capture
     */
    async stop() {
        // If Stop arrived during startup, wait for the provider to finish
        // opening its resources so they can be stopped as well.
        if (this.startup) {
            try {
                await this.startup;
            } catch {
                // A partially started provider can still have resources open.
            }
        } else if (!this.isActive) {
            return;
        }

        console.log('[Session] Stopping...');
        this.isActive = false;
        this.visualizer.stop();
        try {
            // Freeze the audio input before the provider drains its final text.
            await this.audioCaptureManager.stop();
        } finally {
            await this.provider.stop();
        }
        console.log('[Session] Stopped successfully');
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
