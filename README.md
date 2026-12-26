# Math Screensaver для Windows, macOS и Linux

[Требования](requirements.md) · [Векторный эскиз](trefoil.svg)

[Открыть интерактивный макет](preview.html) — скачайте файл и откройте в браузере. Колесо изменяет масштаб, правая кнопка при перетаскивании поворачивает фигуру. F скрывает все элементы интерфейса, оставляя только анимированную фигуру; повторное F возвращает интерфейс. G или ◎ переключает камеру. Двойной щелчок сбрасывает масштаб и поворот.

Концепция. Эскиз восстановлен по последнему макету из обсуждения. Проекции рассчитаны по формуле. Для обновления SVG запустите `python sketch.py`. Тестовые сборки Windows и Debian требуют проверки на целевых системах.

Esc останавливает макет и оставляет кнопку повторного запуска.

## Коллекция
[Общие формулы](collections/) хранятся в этом же репозитории. Для вклада добавьте один JSON по образцу и предложите изменение через pull request.

В палитре (цветной кружок слева внизу) последний пункт — «гирлянда»: зелёная линия с огоньками, которые плавно меняют цвет. Работает с любой формулой в основном виде (WebGL и Canvas), лучше всего с Christmas tree. В миниатюрах остаётся зелёная линия. Выбранный цвет запоминается.

## WebGL preview
Open preview.html offline. Click the formula for the collection. Run python build.py after editing scene.html, curves.js, editor.js, engine.js or collections. See [measurements](TESTS.md).

[Experimental native package instructions](INSTALL.md)

## Maintainer checks
Run `node validate.cjs` to validate submitted curves with the same parser used by the editor. Regenerate preview.html with `python build.py`. In GitHub Actions, manually run Build experimental hosts to assemble the three native targets. Workflow success does not verify lock behaviour, GPU efficiency or actual desktop installation.
