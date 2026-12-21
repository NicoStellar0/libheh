# Swaying green stems with light falling from the surface.
let sway = x + sin(t * 0.5 + y * 6) * 0.03;
let stem = smoothstep(0.55, 0.85, wave(sway * 9));
let sun = noise(x * 6 - t * 0.2, 0, t * 0.3) * (1 - y * 1.8);
mix(hsv(0.56, 1, 0.25), hsv(0.33, 1, 0.8), stem) + rgb(0.5, 0.6, 0.3) * max(sun, 0)
