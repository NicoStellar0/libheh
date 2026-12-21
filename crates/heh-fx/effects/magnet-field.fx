# Blue at rest, red at the bottom, with field lines around recent presses.
let lines = near(0.35, 1.5) * wave(dist(x, y, cx, cy) * 12 - t);
mix(c1, c2, max(press, lines)) * (0.2 + 0.8 * max(press, lines))
