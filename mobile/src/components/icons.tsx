import Svg, { Circle, Path, Rect } from 'react-native-svg';

type Shape =
  | { path: string }
  | { circle: [cx: number, cy: number, r: number] }
  | { rect: [x: number, y: number, width: number, height: number, rx: number] };

const RING: Shape = { circle: [12, 12, 9] };

/** Line icons on a 24 px grid, all drawn with the same stroke. */
const ICONS = {
  check: [RING, { path: 'M8 12.5l2.8 2.8L16 9.5' }],
  pending: [RING, { path: 'M8 12h8' }],
  error: [RING, { path: 'M9 9l6 6' }, { path: 'M15 9l-6 6' }],
  info: [RING, { path: 'M12 11v5' }, { path: 'M12 7.5v.5' }],
  plus: [RING, { path: 'M12 8v8' }, { path: 'M8 12h8' }],
  warning: [{ path: 'M12 4l9 16H3z' }, { path: 'M12 10v4.5' }, { path: 'M12 17.5v.3' }],
  cross: [{ path: 'M6 6l12 12' }, { path: 'M18 6L6 18' }],
  chevronRight: [{ path: 'M9 5l7 7-7 7' }],
  arrowDown: [{ path: 'M12 4v15' }, { path: 'M6 13l6 6 6-6' }],
  phone: [{ rect: [7, 2.5, 10, 19, 2.5] }, { path: 'M11 18h2' }],
  server: [{ rect: [3, 4, 18, 7, 2] }, { rect: [3, 13, 18, 7, 2] }, { path: 'M7 7.5h.01' }, { path: 'M7 16.5h.01' }],
  chat: [{ path: 'M4 5h16v11H9l-5 4z' }],
  network: [
    { circle: [6, 6, 2.5] },
    { circle: [18, 6, 2.5] },
    { circle: [12, 18, 2.5] },
    { path: 'M8.5 6h7' },
    { path: 'M7.2 8.2l3.6 7.6' },
    { path: 'M16.8 8.2l-3.6 7.6' },
  ],
  globe: [RING, { path: 'M3 12h18' }, { path: 'M12 3c3 3.5 3 14.5 0 18' }, { path: 'M12 3c-3 3.5-3 14.5 0 18' }],
  home: [{ path: 'M4 11l8-7 8 7' }, { path: 'M6 10v10h12V10' }],
} satisfies Record<string, Shape[]>;

export type IconName = keyof typeof ICONS;

/** Decorative by default: the text next to an icon carries the meaning. */
export function Icon({
  name,
  color,
  size = 20,
  strokeWidth = 2,
}: {
  name: IconName;
  color: string;
  size?: number;
  strokeWidth?: number;
}) {
  return (
    <Svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke={color}
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    >
      {ICONS[name].map((shape: Shape, index) => {
        if ('path' in shape) return <Path key={index} d={shape.path} />;
        if ('circle' in shape) {
          const [cx, cy, r] = shape.circle;
          return <Circle key={index} cx={cx} cy={cy} r={r} />;
        }
        const [x, y, width, height, rx] = shape.rect;
        return <Rect key={index} x={x} y={y} width={width} height={height} rx={rx} />;
      })}
    </Svg>
  );
}
