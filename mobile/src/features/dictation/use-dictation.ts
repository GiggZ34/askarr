import { ExpoSpeechRecognitionModule, useSpeechRecognitionEvent } from 'expo-speech-recognition';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';

import { recognitionLanguage, withHeard } from './transcript';

/** Why the dictation did not start, or stopped. */
export type DictationProblem = 'denied' | 'unavailable' | 'failed';

/**
 * Dictation into a text field: the speech recognition of the phone writes what it hears
 * after what the field already holds. Nothing is sent anywhere by this hook; the person
 * reads the text, corrects it, and sends or saves it themselves.
 */
export function useDictation({
  value,
  onChange,
  maxLength,
}: {
  value: string;
  onChange: (text: string) => void;
  maxLength: number;
}) {
  const { i18n } = useTranslation();
  const [listening, setListening] = useState(false);
  const [seconds, setSeconds] = useState(0);
  const [problem, setProblem] = useState<DictationProblem | null>(null);
  /** The events reach every field on screen: only the one that started follows them. */
  const mine = useRef(false);
  /** What the field held before the words being heard. */
  const before = useRef('');
  const field = useRef({ value, onChange, maxLength });
  useEffect(() => {
    field.current = { value, onChange, maxLength };
  });

  const ended = useCallback(() => {
    mine.current = false;
    setListening(false);
  }, []);

  useSpeechRecognitionEvent('result', (event) => {
    if (!mine.current) return;
    const text = withHeard(before.current, event.results[0]?.transcript ?? '', field.current.maxLength);
    field.current.onChange(text);
    // A sentence is over: the next one comes after it.
    if (event.isFinal) before.current = text;
  });
  useSpeechRecognitionEvent('error', (event) => {
    if (!mine.current) return;
    // Stopped by the person, or silence: not a failure.
    if (event.error !== 'aborted' && event.error !== 'no-speech' && event.error !== 'speech-timeout') {
      setProblem(
        event.error === 'not-allowed'
          ? 'denied'
          : event.error === 'service-not-allowed' || event.error === 'language-not-supported'
            ? 'unavailable'
            : 'failed',
      );
    }
    ended();
  });
  useSpeechRecognitionEvent('end', () => {
    if (mine.current) ended();
  });

  useEffect(() => {
    if (!listening) return undefined;
    const timer = setInterval(() => setSeconds((spent) => spent + 1), 1000);
    return () => clearInterval(timer);
  }, [listening]);

  // Leaving the screen closes the microphone.
  useEffect(
    () => () => {
      if (mine.current) ExpoSpeechRecognitionModule.abort();
    },
    [],
  );

  const start = useCallback(async () => {
    setProblem(null);
    try {
      const permission = await ExpoSpeechRecognitionModule.requestPermissionsAsync();
      if (!permission.granted) {
        setProblem('denied');
        return;
      }
      if (!ExpoSpeechRecognitionModule.isRecognitionAvailable()) {
        setProblem('unavailable');
        return;
      }
      before.current = field.current.value;
      mine.current = true;
      setSeconds(0);
      setListening(true);
      ExpoSpeechRecognitionModule.start({
        lang: recognitionLanguage(i18n.language),
        interimResults: true,
        continuous: true,
        addsPunctuation: true,
        iosTaskHint: 'dictation',
      });
    } catch {
      ended();
      setProblem('failed');
    }
  }, [ended, i18n.language]);

  const stop = useCallback(() => {
    if (mine.current) ExpoSpeechRecognitionModule.stop();
  }, []);

  return { listening, seconds, problem, start, stop };
}

export type Dictation = ReturnType<typeof useDictation>;
