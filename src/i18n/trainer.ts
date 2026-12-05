// Подписи трейнера (оповещения об автоотключении). Отдельный файл — чтобы не мешать правкам ru.ts/en.ts.
export const trainerRu = {
  // Почему функция выключилась сама (вместо прежнего общего «игра потеряла персонажа»).
  'trainer.alert.offNoValue': '«{name}» выключено: у персонажа в игре сейчас нет этого значения.',
  'trainer.alert.offRange': '«{name}» выключено: значение вышло бы за безопасные пределы. Попробуйте множитель поменьше.',
  'trainer.alert.notRestored': '«{name}»: прежнее значение вернуть не удалось. Перезайдите в мир — игра вернёт его сама.',
  'trainer.alert.offGame': '«{name}» выключено: игра не дала держать это значение. Если нужно, включите снова.',
  'trainer.alert.unavailable': '«{name}»: недоступно на этой версии игры.',
} as const;

export const trainerEn: Record<keyof typeof trainerRu, string> = {
  'trainer.alert.offNoValue': '“{name}” turned off: your character has no such value in the game right now.',
  'trainer.alert.offRange': '“{name}” turned off: the value would go beyond safe limits. Try a smaller multiplier.',
  'trainer.alert.notRestored': '“{name}”: the old value could not be put back. Re-enter the world and the game restores it.',
  'trainer.alert.offGame': '“{name}” turned off: the game did not let us hold this value. Turn it on again if you need it.',
  'trainer.alert.unavailable': '“{name}”: not available on this game version.',
};
