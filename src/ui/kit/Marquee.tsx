// Бегущая строка (решения пользователя 03.12 и 22.12): длинный текст, который не влезает, не обрезается
// многоточием. Он стоит на месте с затуханием у края и плавно ездит влево-вправо только под курсором
// (правило — в kit.css). Влезает — просто стоит. Ширина меряется заново при изменении размеров (ResizeObserver).
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';

/** Скорость, пикселей в секунду; плюс паузы у краёв (они внутри анимации). */
const PX_PER_S = 30;

export function Marquee({ children, className }: { children: ReactNode; className?: string }) {
  const box = useRef<HTMLSpanElement>(null);
  const text = useRef<HTMLSpanElement>(null);
  const [shift, setShift] = useState(0);
  useLayoutEffect(() => {
    const b = box.current, t = text.current;
    if (!b || !t) return;
    const measure = () => setShift(Math.max(0, Math.ceil(t.scrollWidth - b.clientWidth)));
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(b);
    ro.observe(t);
    return () => ro.disconnect();
  }, [children]);
  const moving = shift > 0;
  // доля пауз у краёв — 30% цикла; путь — остальные 70%
  const dur = moving ? Math.max(3, shift / PX_PER_S / 0.7) : 0;
  return (
    <span ref={box} className={`kit-marquee${moving ? ' is-moving' : ''}${className ? ` ${className}` : ''}`}>
      <span ref={text} className="kit-marquee__text"
        style={moving ? { ['--marquee-shift' as string]: `-${shift}px`, ['--marquee-dur' as string]: `${dur * 2}s` } : undefined}>
        {children}
      </span>
    </span>
  );
}
