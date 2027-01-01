<p align="center"><a href="#english">English</a> · <a href="#russian">Русский</a></p>

<a id="english"></a>
# Lumen Logo

The Lumen brand mark is a stylized letter **L**; the top of the vertical stem
is cut diagonally (a ray of light). A single closed contour, without rounded
corners or gradients, it reads well on a 40 px panel.

## Files

| File | Purpose |
|---|---|
| `lumen-mark.svg` | primary mark, accent color `#0078d7`, transparent background |
| `lumen-mark-white.svg` | monochrome white variant for dark/colored backgrounds |
| `lumen-mark.png` | raster export 512×512 (transparent background) |

## Geometry

- `viewBox="0 0 24 24"`, visual center `(12, 12)`.
- Contour: `M4 8.5 L10 2.5 L10 15.5 L20 15.5 L20 21.5 L4 21.5 Z`.
- Stem and horizontal bar thickness: 6 units.
- In the panel the mark is drawn with the same contour via `iced` canvas in the
  color `[panel] accent` (default `#0078d7`).

## Usage

- In panel code: `crates/lumen-panel/src/logo.rs` (contour and rendering).
- In documentation: `README.md` (image `assets/logo/lumen-mark.svg`).
- For desktop/launcher icons in the future, use the 512×512 PNG or SVG
  (recolor `fill` if necessary).

---

<a id="russian"></a>
# Логотип Lumen

Фирменный знак Lumen — стилизованная буква **L**, верх вертикальной стойки
срезан по диагонали (луч света). Один замкнутый контур, без скруглений и
градиентов, хорошо читается на панели высотой 40 px.

## Файлы

| Файл | Назначение |
|---|---|
| `lumen-mark.svg` | основной знак, акцентный цвет `#0078d7`, прозрачный фон |
| `lumen-mark-white.svg` | монохромный белый вариант для тёмных/цветных фонов |
| `lumen-mark.png` | растровый экспорт 512×512 (прозрачный фон) |

## Геометрия

- `viewBox="0 0 24 24"`, визуальный центр `(12, 12)`.
- Контур: `M4 8.5 L10 2.5 L10 15.5 L20 15.5 L20 21.5 L4 21.5 Z`.
- Толщина стойки и горизонтальной полки — 6 единиц.
- В панели знак рисуется тем же контуром через `iced` canvas в цвете
  `[panel] accent` (по умолчанию `#0078d7`).

## Использование

- В коде панели: `crates/lumen-panel/src/logo.rs` (контур и отрисовка).
- В документации: `README.md` (изображение `assets/logo/lumen-mark.svg`).
- Для иконок рабочего стола/лаунчера в будущем использовать PNG 512×512 или
  SVG (при необходимости перекрасить `fill`).
