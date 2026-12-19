// Jot's response/damping pairs, integrated as damped springs rather than
// fixed-duration easing. Retargeting preserves velocity during a reversal.
export const BLOOM = { response: 0.45, damping: 0.55 };
export const SETTLE = { response: 0.30, damping: 0.85 };
export const CONTENT = { response: 0.34, damping: 0.70 };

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
