# Slow green and violet curtains over a dim starfield.
let curtain = noise(x * 4 + sin(t * 0.2), y * 1.5, t * 0.15);
let light = smoothstep(0.35, 0.8, curtain);
let star = hash(i + floor(t * 0.5 + hash(i) * 4) * 17) > 0.94;
hsv(0.4 + curtain * 0.35, 0.9, light) + rgb(0.5, 0.55, 0.7) * star
