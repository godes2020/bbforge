# bbforge

Headless-«Blockbench для ИИ» на Rust. ИИ пишет короткий текстовый скрипт, bbforge выдаёт:

- `.bbmodel` формата **Generic Model** с текстурой внутри: открывается в Blockbench (проверено на 5.2.4);
- автоматическую UV-развёртку и процедурную текстуру: ИИ не считает UV и не рисует 64×64 пикселей вручную;
- анимации Blockbench: rotation/position/scale, linear/smooth(catmullrom)/step, loop/once/hold;
- рендер на CPU без GPU: PNG, сетку из 4 видов, вращение (turntable), проигрывание анимации в GIF/MP4/папку PNG.

Повороты и знаки анимации совпадают с Blockbench (Euler ZYX, любые углы). Это проверяют тесты в `tests/parity.rs`: эталонные числа сняты из живого Blockbench.

![demo](docs/fox_quad.png)

## Почему экономнее Blender/MCP-кликов

| | Blockbench MCP (по одному кубу) | bbforge |
|---|---|---|
| Лиса с 4 ногами, хвостом, 2 анимациями | десятки вызовов инструментов, UV вручную | 1 вызов, ~30 строк |
| Симметрия | дублировать и править | `mirror` / `mx` |
| Текстура | рисовать пиксели | `c`, `mat`, `pal` + точечный `px` |
| Проверка | скриншоты по одному | превью из 4 видов в ответе на build |
| Ошибки | исключения JS | `line 3: expected size WxHxD` |

## Сборка

```powershell
cargo build --release
```

Бинарник: `target/release/bbforge.exe`.

> Если путь к проекту очень длинный, Windows (MAX_PATH) может сломать сборку
> (`build_script_build ... os error 2`). Тогда собирайте с коротким `CARGO_TARGET_DIR`, например `C:\bbt`.

## Подключить к ИИ (MCP)

```powershell
claude mcp add bbforge -- C:\path\to\bbforge.exe mcp
```

Инструменты: `bb_spec` (справка по языку, ~700 токенов), `bb_build` (скрипт → .bbmodel + превью-картинка), `bb_render` (png/gif/mp4), `bb_inspect` (дерево костей и габариты).

## CLI

```powershell
bbforge spec
bbforge build examples/fox.bbf -o fox.bbmodel --png fox.png --tex fox_tex.png
bbforge render examples/fox.bbf -o walk.gif --anim walk --size 400
bbforge render examples/fox.bbf -o spin.gif --turntable 48
bbforge render examples/chest.bbf -o open.png --anim open --at 1 --view iso
bbforge render any.bbmodel -o look.png --view quad     # рендер чужой модели из Blockbench
bbforge inspect examples/fox.bbf
```

Виды: `front back left right top bottom iso iso2 quad` или `yaw,pitch`. MP4 требует `ffmpeg` в PATH.

## Язык (кратко)

```
model fox tex 64x64
pal o=#e07a2e w=#f4efe6 k=#1d1a18
bone body @0,8,0
  box body -3,5,-5 6x5x10 c $o mat fur d=$w
  bone head @0,9,-5
    box head -3,6,-10 6x6x5 c $o mat fur
    face head.n px 0,2 "....../.k..k."
  bone fleg_l @-2,5,-3 mirror          # создаст fleg_r
    box -3,0,-4 2x5x2 c $k
anim walk 0.8s
  fleg_l rx wave 30
  fleg_r rx wave 30 phase 0.5
```

Полная справка: `bbforge spec` ([src/spec.rs](src/spec.rs)). Материалы: plain skin wood bark stone brick metal fur cloth grass leaves glass scales.

## Тесты

```powershell
cargo test --release
```

## Ограничения v0.1

- Только кубы, без mesh-элементов Blockbench.
- Импорт `.bbmodel` нужен для рендера и inspect; обратного перевода в DSL пока нет.
- Анимации только для костей (bone); эффекты и частицы не поддерживаются.
