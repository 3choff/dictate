// Short, controlled opening springs keep surfaces and content responsive.
// Retargeting preserves velocity during a reversal.
export const BLOOM = { response: 0.22, damping: 0.80 };
export const SETTLE = { response: 0.225, damping: 0.85 };
export const CONTENT = { response: 0.20, damping: 0.85 };

export const CONTENT_DELAY_MS = 0;

export function advanceSpring(spring, target, config, elapsed) {
    const frequency = 2 * Math.PI / config.response;
    const steps = Math.max(1, Math.ceil(elapsed / (1 / 240)));
    const dt = elapsed / steps;
    for (let i = 0; i < steps; i++) {
        const acceleration = frequency * frequency * (target - spring.position)
            - 2 * config.damping * frequency * spring.velocity;
        spring.velocity += acceleration * dt;
        spring.position += spring.velocity * dt;
    }
    if (Math.abs(spring.position - target) < 0.0001 && Math.abs(spring.velocity) < 0.001) {
        spring.position = target;
        spring.velocity = 0;
    }
}
