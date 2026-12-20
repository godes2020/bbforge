# Инструкции для ИИ-агентов (Codex, Claude Code, Cursor и др.)

Этот проект — bbforge, движок «Blockbench для ИИ». Модели делаются текстовыми скриптами `.bbf`.

## Рабочий цикл

1. Прочитай справку языка: `bin\bbforge.exe spec`.
2. Напиши скрипт в `models\<имя>.bbf`.
3. Собери модель: `bin\bbforge.exe build models\<имя>.bbf -o out\<имя>.bbmodel --png out\<имя>.png --view quad`.
4. Открой `out\<имя>.png` и посмотри на модель. Исправь скрипт и собери снова. Ошибки содержат номер строки.
5. Отрендерь анимацию: `bin\bbforge.exe render models\<имя>.bbf -o out\<имя>_walk.gif --anim walk`. Вращение: `--turntable 36`.
6. `out\<имя>.bbmodel` открывается в Blockbench как Generic Model.

## Правила

- Не редактируй `.bbmodel` руками и не считай UV: это делает движок.
- Моделируй одну сторону, вторую делай через `mirror` (кость) или `mx` (куб).
- Цвет задавай через `pal`, `c`, `mat`. Через `px` рисуй только детали.
- Pivot `@` ставь в сустав. Кубы должны касаться друг друга.
- Посмотреть структуру модели: `bin\bbforge.exe inspect models\<имя>.bbf`.
- Примеры: `examples\fox.bbf`, `examples\chest.bbf`.

## MCP (если агент поддерживает stdio MCP)

Команда сервера: `bin\bbforge.exe mcp`. Инструменты: `bb_spec`, `bb_build`, `bb_render`, `bb_inspect`.

Codex (`%USERPROFILE%\.codex\config.toml`):

```toml
[mcp_servers.bbforge]
command = "C:\\Users\\<you>\\Desktop\\bbforge\\bin\\bbforge.exe"
args = ["mcp"]
```

Claude Code: `claude mcp add bbforge -- "<путь>\bin\bbforge.exe" mcp`
