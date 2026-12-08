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
  clock: [RING, { path: 'M12 7.5V12l3 2' }],
  error: [RING, { path: 'M9 9l6 6' }, { path: 'M15 9l-6 6' }],
  info: [RING, { path: 'M12 11v5' }, { path: 'M12 7.5v.5' }],
  plus: [RING, { path: 'M12 8v8' }, { path: 'M8 12h8' }],
  warning: [{ path: 'M12 4l9 16H3z' }, { path: 'M12 10v4.5' }, { path: 'M12 17.5v.3' }],
  cross: [{ path: 'M6 6l12 12' }, { path: 'M18 6L6 18' }],
  copy: [{ rect: [9, 9, 11, 11, 2] }, { path: 'M5 15V6a2 2 0 0 1 2-2h9' }],
  // A clipboard: what was copied elsewhere comes here.
  paste: [{ rect: [6, 5, 12, 16, 2] }, { path: 'M9 5a3 3 0 0 1 6 0' }],
  chevronRight: [{ path: 'M9 5l7 7-7 7' }],
  chevronLeft: [{ path: 'M15 5l-7 7 7 7' }],
  play: [{ path: 'M8 5l11 7-11 7z' }],
  person: [{ circle: [12, 8, 3.5] }, { path: 'M5 20c.8-3.5 3.5-5.5 7-5.5s6.2 2 7 5.5' }],
  heart: [{ path: 'M12 20s-7-4.4-7-9.5A4 4 0 0 1 12 8a4 4 0 0 1 7 2.5C19 15.6 12 20 12 20z' }],
  ban: [{ circle: [12, 12, 8.5] }, { path: 'M6 18L18 6' }],
  people: [
    { circle: [9, 8, 3.5] },
    { path: 'M2.5 20a6.5 6.5 0 0 1 13 0' },
    { path: 'M16 4.6a3.5 3.5 0 0 1 0 6.8' },
    { path: 'M18 14.2a6.5 6.5 0 0 1 3.5 5.8' },
  ],
  lock: [{ rect: [5, 11, 14, 9, 2] }, { path: 'M8 11V8a4 4 0 0 1 8 0v3' }],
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
  search: [{ circle: [11, 11, 7] }, { path: 'M20 20l-4-4' }],
  sliders: [
    { path: 'M4 7h9' },
    { path: 'M19 7h1' },
    { path: 'M4 17h1' },
    { path: 'M11 17h9' },
    { circle: [16, 7, 2.5] },
    { circle: [8, 17, 2.5] },
  ],
  list: [{ path: 'M4 7h16' }, { path: 'M4 12h16' }, { path: 'M4 17h10' }],
  // Books on a shelf, the last one leaning.
  shelf: [{ path: 'M4 4v16' }, { path: 'M8 8v12' }, { path: 'M12 6v14' }, { path: 'M16 6l4 14' }],
  add: [{ path: 'M12 5v14' }, { path: 'M5 12h14' }],
  send: [{ path: 'M12 19V5' }, { path: 'M6 11l6-6 6 6' }],
  mic: [{ rect: [9, 3, 6, 12, 3] }, { path: 'M5.5 11.5a6.5 6.5 0 0 0 13 0' }, { path: 'M12 18v3' }],
  tick: [{ path: 'M5 12.5l4.5 4.5L19 7.5' }],
  calendar: [{ rect: [3, 5, 18, 16, 2] }, { path: 'M3 10h18' }, { path: 'M8 3v4' }, { path: 'M16 3v4' }],
  bookmark: [{ path: 'M6 4h12v17l-6-4-6 4z' }],
  // A screen on its stand.
  tv: [{ rect: [3, 5, 18, 12, 2] }, { path: 'M8 21h8' }, { path: 'M12 17v4' }],
  film: [{ rect: [3, 4, 18, 16, 2] }, { path: 'M3 9h18' }, { path: 'M8 4v5' }, { path: 'M16 4v5' }],
  offline: [
    { path: 'M3 9a14 14 0 0 1 5-2.6' },
    { path: 'M12.5 5.5A14 14 0 0 1 21 9' },
    { path: 'M6.5 12.6a9 9 0 0 1 3.4-1.8' },
    { path: 'M14.6 11a9 9 0 0 1 2.9 1.6' },
    { path: 'M10 16.2a4 4 0 0 1 4 0' },
    { path: 'M12 19.6v.2' },
    { path: 'M4 4l16 16' },
  ],
  // The ten ratings, each drawn as the French saying that names it: a film can be
  // "un navet" (a turnip), "un bijou" (a jewel), "une claque" (a slap)…
  // 1, "une bouse".
  rating1: [
    { path: 'M9.8 8.5c-.3-2.2 1.7-2.6 2.2-5 1.4 1.2 2.6 3 2.2 5' },
    { path: 'M9 8.5h6a2.4 2.4 0 0 1 0 4.8H9a2.4 2.4 0 0 1 0-4.8z' },
    { path: 'M6.5 13.3h11a3.1 3.1 0 0 1 0 6.2h-11a3.1 3.1 0 0 1 0-6.2z' },
  ],
  // 2, "une daube": a stew in its pot.
  rating2: [
    { path: 'M5 11.5h14v4.5a4 4 0 0 1-4 4H9a4 4 0 0 1-4-4z' },
    { path: 'M2.5 13.5H5' },
    { path: 'M19 13.5h2.5' },
    { path: 'M4 11.5c.6-2.3 3.8-3.8 8-3.8s7.4 1.5 8 3.8' },
    { path: 'M12 7.7V5.8' },
    { path: 'M9 4.2c-.6-.8.6-1.4 0-2.2' },
    { path: 'M15 4.2c-.6-.8.6-1.4 0-2.2' },
  ],
  // 3, "un navet".
  rating3: [
    {
      path: 'M12 8.5c3.8 0 6.5 2 6.5 5 0 3-3.2 4.3-5.3 5.2-.6.3-1 1.2-1.2 2.8-.2-1.6-.6-2.5-1.2-2.8C8.7 17.8 5.5 16.5 5.5 13.5c0-3 2.7-5 6.5-5z',
    },
    { path: 'M12 8.5V4' },
    { path: 'M12 8.5C11 6 9.2 4.5 7 4' },
    { path: 'M12 8.5c1-2.5 2.8-4 5-4.5' },
  ],
  // 4, "soporifique".
  rating4: [{ path: 'M4 12h7l-7 8h7' }, { path: 'M13.5 6.5h5l-5 5.5h5' }, { path: 'M18.5 2h3.5l-3.5 3.5H22' }],
  // 5, "ça ne casse pas trois pattes à un canard".
  rating5: [
    { circle: [15.5, 7.5, 3.5] },
    { path: 'M19 7.5h3l-2.3 2.2' },
    { path: 'M15 6.8h.01' },
    {
      path: 'M12.3 9.2C10.3 9.7 8.5 10.8 7 12.3 6 11.7 4.5 11.4 3 11.6c0 4.6 3.5 7.9 8.5 7.9H15c3.2 0 5.5-2.2 5.5-5 0-1.7-.9-3.2-2.3-4.1',
    },
  ],
  // 6, "un carton".
  rating6: [
    { path: 'M3.5 8L12 4l8.5 4v8.5L12 20.5l-8.5-4z' },
    { path: 'M3.5 8L12 12l8.5-4' },
    { path: 'M12 12v8.5' },
    { path: 'M7.7 6l8.5 4' },
  ],
  // 7, "une pépite".
  rating7: [
    { path: 'M4.5 15.5L7 10l5-2.5 5.5 2.5 2 5.5-4 4.5h-7z' },
    { path: 'M7 10l4 4 6.5-3.5' },
    { path: 'M11 14l-2.5 6' },
    { path: 'M19.5 2.5V6' },
    { path: 'M17.75 4.25h3.5' },
    { path: 'M4.5 4.5v2' },
    { path: 'M3.5 5.5h2' },
  ],
  // 8, "un bijou".
  rating8: [
    { path: 'M6.5 4h11l4 5.5L12 20.5 2.5 9.5z' },
    { path: 'M2.5 9.5h19' },
    { path: 'M9.5 4L8 9.5l4 11 4-11L14.5 4' },
  ],
  // 9, "une claque": an open hand.
  rating9: [
    { path: 'M18 11V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2' },
    { path: 'M14 10V4a2 2 0 0 0-2-2a2 2 0 0 0-2 2v2' },
    { path: 'M10 10.5V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2v8' },
    {
      path: 'M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.86-5.99-2.34l-3.6-3.6a2 2 0 0 1 2.83-2.82L7 15',
    },
  ],
  // 10, "un chef-d'œuvre": a picture on its hook.
  rating10: [
    { rect: [3, 6.5, 18, 14, 1.5] },
    { path: 'M8.5 6.5L12 3l3.5 3.5' },
    { path: 'M6.5 17l3.5-4 2.5 2.5 2-2 3 3.5' },
    { circle: [16, 10.5, 1] },
  ],
} satisfies Record<string, Shape[]>;

export type IconName = keyof typeof ICONS;

/** The icon of a rating from 1 to 10. */
export function ratingIcon(rating: number): IconName {
  const name = `rating${rating}`;
  return name in ICONS ? (name as IconName) : 'pending';
}

/** Filled star in front of a rating. Decorative, like the line icons. */
export function Star({ color, size = 14 }: { color: string; size?: number }) {
  return (
    <Svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill={color}
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    >
      <Path d="M12 3l2.7 5.6 6.1.8-4.5 4.2 1.1 6-5.4-3-5.4 3 1.1-6L3.2 9.4l6.1-.8z" />
    </Svg>
  );
}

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
