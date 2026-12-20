# DESIGN.md — Inglés Teacher

Sistema visual **"cuaderno cálido"**: papel crema, terracota y Bricolage
Grotesque. Cercano y humano (es un companero de estudio, no una
herramienta), pero funcional: la jerarquía la mandan el contenido y los
estados.

## Principios

1. **Calidez sobre frialdad**: fondos papel (`--bg`), nunca gris azulado;
   sombras con tinte cálido, nunca negro puro.
2. **Un solo acento**: el terracota marca acción primaria y actividad
   (medidor de voz, progreso). Los estados semánticos (ok/warn/bad) son
   los únicos otros colores con carga de significado.
3. **Display solo para titulares**: h1/h2/h3 y el score grande. El cuerpo
   es system-ui (legibilidad y peso de carga cero).
4. **Estado siempre con texto + color**: los chips nunca comunican solo
   con color (accesibilidad); el veredicto del score lleva label en español.
5. **Verificar antes de decir**: cada cambio de UI se comprueba con
   `impeccable detect` (limpio = 0 hallazgos), capturas Playwright y las
   pruebas e2e/unitarias existentes.

## Tokens (`src/index.css`)

### Color — tema claro (papel)

| Token | Valor | Uso |
|---|---|---|
| `--bg` | `#FAF6F0` | fondo de página |
| `--surface` | `#FFFDFA` | tarjetas, botones secundarios |
| `--text` | `#2A241D` | tinta principal |
| `--muted` | `#6E6459` | texto secundario, hints, placeholders |
| `--line` | `#E7DFD3` | bordes sutiles de tarjetas |
| `--line-strong` | `#D3C7B6` | bordes de controles (decorativo) |
| `--accent` | `#B4451F` | terracota: botones primarios, medidor |
| `--accent-strong` | `#9A3A19` | hover del acento (oscurece) |
| `--on-accent` | `#FFFDFA` | texto sobre terracota |
| `--accent-tint` | `#F7E8E0` | fondo suave del acento (hover secundario, selección) |
| `--ok` / `--warn` / `--bad` | `#2F7D46` / `#9A6700` / `#B3372A` | estados sobre superficie |
| `--chip-ok-bg` / `--chip-ok-fg` | `#EAF3EC` / `#266B3B` | chip "Listo" |
| `--chip-warn-bg` / `--chip-warn-fg` | `#F8F1E2` / `#7A5200` | chip "En progreso" |

### Color — tema oscuro (carbón cálido)

| Token | Valor |
|---|---|
| `--bg` / `--surface` | `#171412` / `#201C18` |
| `--text` / `--muted` | `#F0EAE1` / `#A89C8D` |
| `--line` / `--line-strong` | `#37312A` / `#4A4238` |
| `--accent` / `--accent-strong` | `#E8825E` / `#F29B7C` (el hover **aclara**) |
| `--on-accent` | `#201C18` |
| `--accent-tint` | `#33231C` |
| `--ok` / `--warn` / `--bad` | `#6FCF8E` / `#D4A72C` / `#F87168` |
| `--chip-ok-bg` / `--chip-ok-fg` | `#1E2A20` / `#6FCF8E` |
| `--chip-warn-bg` / `--chip-warn-fg` | `#2B2416` / `#D4A72C` |

Todos los pares de texto ≥ 4.5:1 (AA) y los grandes/iconos ≥ 3:1 en los dos
temas, verificados con script de luminancia WCAG antes de fijar la paleta.
Sobre tintes se usan las variantes `-deep` (claro) o los colores base
(oscuro), nunca grises.

### Sombras

- `--shadow`: `0 1px 2px` + `0 4px 14px`, tinte cálido (claro) / negro suave (oscuro).
- `--shadow-lift`: hover de tarjetas de módulos.
- Todo sombreado lleva desfase y blur; sin halos de color a offset cero.

### Tipografía

- **Display**: Bricolage Grotesque (variable 200–800, subconjuntos latin y
  latin-ext, OFL-1.1 en `src/assets/fonts/OFL-Bricolage.txt`), servida
  local con `@font-face` + `font-display: swap`. Sin CDN: la app es
  offline. Elegida **en vez de** Fraunces, Inter, Space Grotesk o Geist:
  el chequeo `overused-font` las marca como las caras a las que converge
  la UI generada por IA; Bricolage es un grotesque con carácter propio
  (terminales irregulares, calidez editorial) que encaja con el papel y
  el terracota sin caer en ese conjunto.
- **Cuerpo**: `system-ui, -apple-system, 'Segoe UI', sans-serif`.
- **IPA**: `'Charis SIL', 'Doulos SIL', system-ui` (clase `.ipa`).
- Escala: h1 `clamp(1.9rem, 4.5vw, 2.4rem)` peso 700; h2 `1.25rem` peso
  650; h3 de módulo 650; score `3.25rem` peso 700. Encabezados con
  `text-wrap: balance`, párrafos con `text-wrap: pretty` (evita palabras
  huérfanas).

## Patrones

- **Tarjeta de sección** (`.mic-test`, `.models`, `.pronunciation`):
  superficie, borde `--line`, radio 16px, `--shadow`, padding 1.25/1.5rem.
- **Botón primario**: fondo terracota, texto `--on-accent`, radio 10px,
  peso 600; hover `--accent-strong`; active `translateY(1px)`.
- **Botón secundario** (`.btn-secondary`): superficie + borde
  `--line-strong`; hover tinte de acento. No compite con la acción principal.
- **Focus**: `:focus-visible` con outline 2px terracota, offset 2px, global.
- **Chip de estado**: tinte + tinta segura, siempre con texto
  ("Listo", "En progreso", "Pendiente").
- **Score de pronunciación**: número grande en Fraunces coloreado por
  veredicto (`data-verdict`), label en español,IPA por palabra, máximo
  2 correcciones con consejo articulatorio.
- **Motion**: transiciones de 80–140ms solo en color/transform; se
  desactivan por completo con `prefers-reduced-motion: reduce`.

## Prohibiciones

- No introducir colores fuera de esta paleta sin re-verificar contraste.
- No grises sobre superficies tintadas (usar las variantes semánticas).
- No comunicar estado solo con color.
- No fuentes remotas ni CDNs (offline-first, ver `docs/SEGURIDAD.md`).
- No relajar pruebas para que pasen: los testids y textos accesibles son
  contrato (`data-testid`, nombres de headings, `role=status/alert`).

## Excepciones documentadas del detector

- `cream-palette` está suprimida en `.impeccable/config.json` (regla
  compartida, versionada). El fondo crema **es deliberado**: es la base
  del mundo visual "cuaderno cálido" (papel + terracota + display
  propio), con todos los pares de contraste verificados WCAG y
  documentados arriba. No es el crema por defecto que el detector
  sospecha: la paleta entera se eligió y se verificó como conjunto.
- `overused-font` **no** se suprime: se atendió cambiando la tipografía
  (Fraunces → Bricolage Grotesque). Una regla suprimida es una decisión
  de diseño; una tipografía de convergencia es un fallo de oficio.