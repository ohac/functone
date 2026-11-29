# M4.4 DSP equations

This document defines the coefficient and level-processing conventions for
M4.4. Audio storage remains signed Q4.28. DSP state and intermediate arithmetic
use `f64`; each operation quantizes its output once through `Sample::from_f64`,
which rounds ties to even and saturates to the i32 Q4.28 range.

## Biquad

For sample rate `Fs`, cutoff/center frequency `f`, quality `Q`, gain `G` dB,
and shelf slope `S`, define:

```text
w0 = 2*pi*f/Fs
c  = cos(w0)
s  = sin(w0)
alpha = s/(2*Q)                 # Q-based filters and Peaking
A = 10^(G/40)
alpha_s = (s/2) * sqrt((A + 1/A) * (1/S - 1) + 2)
beta = 2*sqrt(A)*alpha_s       # shelves
```

`S` is used only by shelves and must satisfy `0 < S <= 1`. `G` is used by
Peaking and Shelf filters. Frequency must satisfy `0 < f < Fs/2`. Q is used by
the Q-based modes, including Peaking, and must be finite and positive; shelves
do not use Q. Coefficients below are raw coefficients; divide all six by `a0`
before processing.

| Type | b0 | b1 | b2 | a0 | a1 | a2 |
|---|---:|---:|---:|---:|---:|---:|
| Low Pass | `(1-c)/2` | `1-c` | `(1-c)/2` | `1+alpha` | `-2c` | `1-alpha` |
| High Pass | `(1+c)/2` | `-(1+c)` | `(1+c)/2` | `1+alpha` | `-2c` | `1-alpha` |
| Band Pass, constant peak | `alpha` | `0` | `-alpha` | `1+alpha` | `-2c` | `1-alpha` |
| Notch | `1` | `-2c` | `1` | `1+alpha` | `-2c` | `1-alpha` |
| All Pass | `1-alpha` | `-2c` | `1+alpha` | `1+alpha` | `-2c` | `1-alpha` |
| Peaking | `1+alpha*A` | `-2c` | `1-alpha*A` | `1+alpha/A` | `-2c` | `1-alpha/A` |

Low Shelf uses:

```text
b0 = A*((A+1) - (A-1)*c + beta)
b1 = 2*A*((A-1) - (A+1)*c)
b2 = A*((A+1) - (A-1)*c - beta)
a0 = (A+1) + (A-1)*c + beta
a1 = -2*((A-1) + (A+1)*c)
a2 = (A+1) + (A-1)*c - beta
```

High Shelf uses:

```text
b0 = A*((A+1) + (A-1)*c + beta)
b1 = -2*A*((A-1) + (A+1)*c)
b2 = A*((A+1) + (A-1)*c - beta)
a0 = (A+1) - (A-1)*c + beta
a1 = 2*((A-1) - (A+1)*c)
a2 = (A+1) - (A-1)*c - beta
```

Per channel, direct-form I processing is:

```text
y[t] = b0*x[t] + b1*x[t-1] + b2*x[t-2]
       - a1*y[t-1] - a2*y[t-2]
```

The four delay values start at zero per render and survive coefficient
updates. Controls are read at the current absolute input frame. Recompute
coefficients only when a relevant parameter's `f64::to_bits()` changes. Each
channel has independent history. Any invalid parameter, non-finite coefficient,
or non-finite intermediate/output returns an error; the operation does not
silently reset or clamp unstable state.

## Compressor

At each main frame `t`, peak detector amplitude `p[t]` is the largest absolute
normalized sample in the detector's channels and inclusive frame window
`[t,t+lookahead]`. The main audio is its own detector when no sidechain is
connected. Positioned reads outside the detector range are zero. Level is
`L=20*log10(p)` dBFS; `p=0` is treated as negative infinity and requests zero
dB gain reduction.

For threshold `T`, ratio `R >= 1`, the hard-knee gain reduction in dB is:

```text
GR = 0                              if L <= T
GR = T + (L-T)/R - L               otherwise
```

Soft knee width `W > 0` uses zero reduction for `L <= T-W/2`, the hard-knee
law for `L >= T+W/2`, and this quadratic transition in between:

```text
GR = (1/R - 1) * (L - T + W/2)^2 / (2*W)
```

Convert target reduction to linear gain `g_target=10^(GR/20)`. Smooth gain in
the linear domain. When target gain is lower than the prior gain use attack
frames `N`; otherwise use release frames `N`:

```text
alpha = exp(-1/N)                 if N > 0
g[t] = alpha*g[t-1] + (1-alpha)*g_target
```

For `N=0`, set `g[t]=g_target`. Initial gain is 1.0. Makeup Control `M` dB
converts to `m=10^(M/20)`. Output is `x[t]*g[t]*m`, using one final Q4.28
round/saturate per sample. A single gain is shared across main channels.

## Sample Peak Limiter

The limiter uses the same linked peak window. Convert ceiling `C` dBFS to
`c=10^(C/20)`. For peak `p`, requested gain is `g_target=min(1,c/p)` when
`p>0`, else 1.0. Gain reduction is immediate. When target rises, release
smoothing uses the same one-pole equation as above, initialized at unity.
There is no output delay: the lookahead samples inform gain at the current
main frame. Quantized output is finally bounded by
`floor(c * 2^28)` raw Q4.28 units independently for the positive and negative
limits, intersected with the asymmetric i32 range, so sample peaks cannot
exceed the specified ceiling after quantization. This checks discrete samples
only and does not promise a bound between samples.
