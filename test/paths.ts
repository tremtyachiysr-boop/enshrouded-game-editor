import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Корень проекта = родитель editor/ (этот файл лежит в editor/test/).
const HERE = dirname(fileURLToPath(import.meta.url));
export const PROJECT_ROOT = join(HERE, '..', '..');

export const SANDBOX_DIR = join(PROJECT_ROOT, 'сейвы-копии', 'песочница');
export const SANDBOX_CHARACTER = join(SANDBOX_DIR, 'character0.ksd');
export const SANDBOX_WORLD = join(SANDBOX_DIR, 'world0.ksd');
export const EXPORT_DIR = join(PROJECT_ROOT, 'данные-игры', 'выгрузка-полная-build27054636');
export const LOCA_DIR = join(PROJECT_ROOT, 'данные-игры', 'локализация');
export const POINT_SOURCES = join(PROJECT_ROOT, 'данные-игры', 'источники-очков-навыков.json');
