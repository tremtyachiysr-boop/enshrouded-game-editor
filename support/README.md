# Файлы поддержки версий игры

Подписанные файлы `<сборка Steam>.ens-support` (формат и правила — `crates/ens-support`).
Программа ищет их в папке `support` рядом с exe и в данных программы
(`%LOCALAPPDATA%\local.enshrouded.editor\support`, куда кладёт кнопка «Добавить файл поддержки» в «О программе»).

Порядок выпуска после патча игры:

1. `ens support make <папка игры> --serial <N> --profile crates/ens-live/profiles/<сборка>.json --issued ГГГГ-ММ-ДД [--save-verified] [--off teleport,…] -o support/<сборка>.json`
2. Проверка в игре.
3. `ens support sign support/<сборка>.json -o support/<сборка>.ens-support` (закрытый ключ — `%USERPROFILE%\.ens-keys\support.key`, не в проекте).
4. `ens support verify support/<сборка>.ens-support --game <папка игры>`.

Номер `serial` только растёт (общий для всех сборок); откат на старый файл программа не принимает.
