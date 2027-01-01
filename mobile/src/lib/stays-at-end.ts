import { useCallback, useEffect, useRef } from 'react';
import { Keyboard, type NativeScrollEvent, type NativeSyntheticEvent } from 'react-native';

/** How far from its last line a list still counts as being on it. */
const NEAR = 48;

type Position = Pick<NativeScrollEvent, 'contentOffset' | 'contentSize' | 'layoutMeasurement'>;

/** Whether a list shows its last line. */
export function atEnd({ contentOffset, contentSize, layoutMeasurement }: Position): boolean {
  return contentSize.height - (contentOffset.y + layoutMeasurement.height) <= NEAR;
}

/**
 * Keeps a list on its last line: when it fills, when it grows, and when the keyboard
 * takes room from it. It lets go once the reader scrolls up, and takes hold again when
 * they come back down or when `follow` is called.
 */
export function useStaysAtEnd(toEnd: () => void) {
  const follows = useRef(true);
  const latest = useRef(toEnd);
  latest.current = toEnd;
  const follow = useCallback(() => {
    follows.current = true;
    latest.current();
  }, []);
  const go = () => {
    if (follows.current) latest.current();
  };
  // Once the keyboard is up: the list reaches its new height at the end of the keyboard's
  // animation, after the layout that announced it.
  useEffect(() => {
    const shown = Keyboard.addListener('keyboardDidShow', () => {
      if (follows.current) latest.current();
    });
    return () => shown.remove();
  }, []);
  const settle = (event: NativeSyntheticEvent<NativeScrollEvent>) => {
    follows.current = atEnd(event.nativeEvent);
  };
  return {
    handlers: {
      onContentSizeChange: go,
      onLayout: go,
      onScrollBeginDrag: () => {
        follows.current = false;
      },
      onScrollEndDrag: settle,
      onMomentumScrollEnd: settle,
    },
    follow,
  };
}
