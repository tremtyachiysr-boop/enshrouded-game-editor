// Сбой отрисовки одной вкладки (например, после патча игры в данных нет нужного числа) не должен
// превращать всё окно в белое: вкладка показывает короткое сообщение, остальное окно работает.
import { Component, type ReactNode } from 'react';

export class ErrorBoundary extends Component<{ fallback: ReactNode; children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError(): { failed: boolean } {
    return { failed: true };
  }

  componentDidCatch(error: unknown): void {
    console.error('вкладка не отрисована:', error);
  }

  render(): ReactNode {
    return this.state.failed ? this.props.fallback : this.props.children;
  }
}
