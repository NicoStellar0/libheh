# Light effects

An effect is a short program that runs once per LED, many times a second, and
returns that LED's colour. Write it on the Lighting page under "Write your own":
the board above shows it while you type. "Store as effect" sends it to the keyboard,
where it runs without the browser.

```
# A ring that breathes around the centre.
let ring = wave(dist(x, y, cx, cy) * 3 - t * 0.5);
mix(c2, c1, ring) * (0.3 + 0.7 * ring)
```

- `#` starts a comment.
- `let name = value;` keeps a number or a colour. A name can be set only once.
- The last line is the colour.
- There are no loops. A keyboard can therefore never hang on an effect.

## Inputs

| Name | Meaning |
| --- | --- |
| `x`, `y` | Position of the LED. The board is 1 wide; `y` uses the same scale and grows downwards |
| `cx`, `cy` | Centre of the board |
| `i`, `count` | Number of this LED, and how many there are |
| `t` | Seconds, following the speed setting |
| `press` | How far the key is down, 0 to 1 |
| `age` | Seconds since the key was last pressed |
| `heat` | How much the key was used lately, 0 to 1 |
| `c1`, `c2` | The two colours chosen on the page |
| `pi` | 3.14159… |

Underglow LEDs have no key, so `press` and `heat` stay 0 there.

## Colours

| Function | Result |
| --- | --- |
| `hsv(hue, saturation, value)` | Hue goes around once from 0 to 1 and then repeats |
| `rgb(red, green, blue)` | |
| `mix(a, b, k)` | `a` at `k` = 0, `b` at `k` = 1. Works with numbers too |

Colours can be added, and multiplied by a number: write `colour * number`, in that
order. Values above 1 are cut off.

## Numbers

Operators, strongest first: `-a !a`, `^`, `* / %`, `+ -`, `< <= > >= == !=`, `&&`,
`||`, `condition ? a : b`. Dividing by 0 gives 0. Conditions are 1 or 0.

| Function | Result |
| --- | --- |
| `sin` `cos` `abs` `sqrt` `floor` `fract` `min` `max` `pow` | As usual. `fract` is the part after the point |
| `clamp(v, low, high)` | `v` kept inside the limits |
| `smoothstep(from, to, v)` | Soft step from 0 to 1 |
| `wave(v)` | Sine from 0 to 1, one period per 1 |
| `tri(v)` | The same as a triangle, 0 at whole numbers |
| `hash(v)` | Random number from 0 to 1, always the same for the same whole `v` |
| `noise(x, y, z)` | Soft random clouds. Use time as `z` |
| `dist(x1, y1, x2, y2)` | Distance |
| `angle(dx, dy)` | Direction from 0 to 1 |
| `ripple(speed, width)` | Brightness of rings around recent presses |
| `near(radius, seconds)` | Brightness around recent presses, fading out |

## Limits

A keyboard says how many bytes an effect may have; the page shows how many yours
needs. A program can hold 32 numbers in variables, and a colour counts as three.

## Publish yours

Effects in [`crates/heh-fx/effects`](../crates/heh-fx/effects) appear in the page
under "From the community". [How to add one](../CONTRIBUTING.md#add-a-light-effect).
