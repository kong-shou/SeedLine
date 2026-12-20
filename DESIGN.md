# SeedLine Design System (`DESIGN.md`)

## 1. Visual Direction

- **Style**: Flat Anime / ACG aesthetic inspired by **Nahida (纳西妲)** — crisp surfaces, 1px antique gold outlines, clean geometric iconography, zero skeuomorphism, zero heavy drop shadows.
- **Signature Motifs**:
  - **Outer frame**: Clean rounded rectangle with crisp `1.5px` Sumeru antique gold border (**no vines hugging the outer border**).
  - **Background layer**: Delicate low-opacity flat botanical **vine & leaf tendrils** + faint Sumeru mandala halo watermark flowing behind cards.
  - **Top-left emblem**: Crisp geometric **Four-Leaf Sigil (四叶印)** inside a gold-trimmed frame.
  - **Character accents**: Optional tasteful circular gold-rimmed Nahida medallion sticker in header and ultra-soft bottom-right corner watermark (low opacity so text contrast stays high).
  - **Collapsed edge handle**: Thin rounded pill bar (`5px x 108px`, gesture home-bar proportions) with a tiny antique gold tip cap.

## 2. Color Palettes (Calibrated from Reference Art)

### Light Theme — 白草净善 (Default Day)
| Token | Hex | Usage |
| :--- | :--- | :--- |
| `--bg` | `#F3F6EC` | App window backdrop |
| `--surface` | `#FCFDF8` | Cards / drawer main background (warm porcelain ivory) |
| `--surface-2` | `#EFF4E6` | Header / footer / secondary panel surface |
| `--surface-hover` | `#E3ECD4` | Hover tint |
| `--border` | `#CBD8B8` | Subtle flat divider / card border |
| `--border-strong` | `#9CB482` | Active divider / timeline trunk |
| `--text` | `#1F3B24` | Primary text (deep pine green ink) |
| `--text-muted` | `#526B4D` | Secondary text |
| `--text-subtle` | `#78906D` | Timestamps / labels |
| `--primary` | `#5FA838` | Dendro leaf emerald (active states, `feat` nodes) |
| `--primary-soft` | `#E5F2D9` | Soft emerald tint |
| `--moss` | `#799E5F` | Vine motif / circular halo / `doc` nodes |
| `--jade` | `#68A889` | Ribbon teal-jade (`opt` nodes) |
| `--gold` | `#C4AE6A` | Sumeru antique gold (borders, `init` nodes, notifications) |
| `--gold-deep` | `#9F8542` | High-contrast gold text |
| `--gold-soft` | `#F7F1DF` | Soft gold badge background |
| `--fix` | `#C96A50` | Bug fix accent (`fix` nodes) |
| `--fix-soft` | `#FBE9E3` | Soft fix background |
| `--push` | `#5E7BA8` | GitHub upload accent (`push` / `release` nodes) |
| `--push-soft` | `#E6EDF7` | Soft push background |

### Dark Theme — 幽林夜梦 (Default Night)
| Token | Hex | Usage |
| :--- | :--- | :--- |
| `--bg` | `#0D1510` | Deep Sumeru night forest |
| `--surface` | `#142018` | Drawer / card background |
| `--surface-2` | `#1A291F` | Header / footer / secondary surface |
| `--surface-hover` | `#213427` | Hover tint |
| `--border` | `#2C4332` | Subtle flat divider |
| `--border-strong` | `#46694E` | Active divider |
| `--text` | `#ECF2E3` | Warm ivory primary text |
| `--text-muted` | `#A9BF9F` | Muted sage secondary text |
| `--text-subtle` | `#748F6D` | Forest mist labels |
| `--primary` | `#7EC857` | Luminous Dendro leaf |
| `--primary-soft` | `#213B22` | Soft dark emerald tint |
| `--moss` | `#6E9158` | Night moss vines & halo |
| `--jade` | `#78BFA0` | Night jade ribbon |
| `--gold` | `#D6C285` | Moonlight Sumeru gold |
| `--gold-deep` | `#B8A05E` | Secondary gold |
| `--gold-soft` | `#2C2719` | Soft dark gold badge |
| `--fix` | `#E0876D` | Bug fix accent |
| `--fix-soft` | `#35201B` | Soft dark fix bg |
| `--push` | `#8AA9DB` | GitHub upload accent |
| `--push-soft` | `#1E2839` | Soft dark push bg |

## 3. Typography & Geometry

- **Font**: `"Segoe UI"`, `"Microsoft YaHei UI"` (via DirectWrite), crisp hinting at all DPI scales.
- **Corner Radii**: Drawer `16px`, Cards `12px`, DAG Nodes `11px`, Buttons/Badges `8px`, Edge Pill `999px`.
- **DAG Node Visuals**: Horizontal left-to-right rounded rectangles, `1.6px` colored border by `type`, gold connection ears on left/right edges, `1.9px` moss connecting lines with tiny gold midpoint dot (dashed dimmed lines for abandoned/unmerged branches).

## 4. Motion Specification (M4)

All animations run on an **on-demand 60fps Direct2D timer** (**0% CPU when idle**). Respect a `reduced_motion` toggle and Windows accessibility preference.

1. **Edge Pill Bar**:
   - Hover widen: `5px -> 8px`, `140ms ease-out`.
   - New node arrival: tiny gold tip dot pulses 2-3 times then stays steady until drawer opens.
   - Dock drag & snap: semi-transparent green edge preview within `16px` of screen border; snap settle `180ms ease-out`.
2. **Drawer Expand / Collapse**:
   - Expand: slide from dock edge + fade in + `0.97 -> 1.0` subtle scale (`220ms ease-out`).
   - Collapse: reverse slide + fade out (`160ms ease-in`).
   - Background vines subtle parallax offset (`4-6px`, delayed `40ms`).
3. **Controls**:
   - Four-Leaf Sigil: hover rotates gently `45deg`; manual refresh spins `360deg` with brief gold halo (`320ms`).
   - Segmented filters & view switcher (`全部/维护中/已暂停`, `竖排清单/分支节点图`): sliding pill indicator morphs position & width (`180ms ease-out`).
4. **Cards & Views**:
   - Card hover: border eases to `--gold`, right indicator shifts `+3px`; press micro-scale `0.985` (`90ms`).
   - List <-> Detail transition: horizontal slide + fade (`200ms`).
   - Copy action: icon morphs briefly to check mark `✓` + toast slides in for `1.5s`.
5. **SeedLine DAG Growth (Signature Animation)**:
   - Branch edge draw-in from parent to child (`240ms`), followed by node scale `0.86 -> 1.0` + fade-in and midpoint gold dot pop.
   - Hovering a node highlights its ancestor & descendant edges in `--primary` while gently dimming unrelated branches.
   - Initial DAG open cascades left-to-right from the `init` seed node within `350ms` total.
