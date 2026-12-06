import { matching, mentionQuery, mentioned, splitMentions, withMention } from './mentions';

const CAMILLE = { id: 'c', name: 'Camille' };
const SAM = { id: 's', name: 'Sam' };
const SAMUEL = { id: 'l', name: 'Samuel' };
const ELODIE = { id: 'e', name: 'Élodie' };
const JEAN_PAUL = { id: 'j', name: 'Jean Paul' };
const UNNAMED = { id: 'o', name: '' };

describe('mentionQuery', () => {
  it('reads what is typed after an @ at the end', () => {
    expect(mentionQuery('Ce soir avec @')).toBe('');
    expect(mentionQuery('Ce soir avec @ca')).toBe('ca');
    expect(mentionQuery('@Sam')).toBe('Sam');
  });

  it('is null once the mention is finished or when there is none', () => {
    expect(mentionQuery('Ce soir avec @Camille ')).toBeNull();
    expect(mentionQuery('Un film')).toBeNull();
    expect(mentionQuery('ecrire a moi@exemple')).toBeNull();
  });
});

describe('matching', () => {
  it('finds the names that start with what is typed, whatever the case and accents', () => {
    expect(matching([CAMILLE, SAM, SAMUEL, ELODIE], 'sa')).toEqual([SAM, SAMUEL]);
    expect(matching([CAMILLE, ELODIE], 'elo')).toEqual([ELODIE]);
    expect(matching([CAMILLE, SAM], '')).toEqual([CAMILLE, SAM]);
  });

  it('leaves out someone without a name', () => {
    expect(matching([UNNAMED, SAM], '')).toEqual([SAM]);
  });
});

describe('withMention', () => {
  it('replaces what was being typed with the whole name', () => {
    expect(withMention('Ce soir avec @ca', 'Camille')).toBe('Ce soir avec @Camille ');
    expect(withMention('@', 'Jean Paul')).toBe('@Jean Paul ');
  });
});

describe('mentioned', () => {
  it('gives each person mentioned once, in the order of the text', () => {
    expect(mentioned('Avec @Sam et @Camille, puis encore @sam.', [CAMILLE, SAM])).toEqual(['s', 'c']);
  });

  it('does not take a name for the start of another', () => {
    expect(mentioned('Avec @Samuel', [SAM, SAMUEL])).toEqual(['l']);
    expect(mentioned('Avec @Samy', [SAM])).toEqual([]);
  });

  it('knows names in several words and with accents', () => {
    expect(mentioned('Avec @Jean Paul et @élodie !', [JEAN_PAUL, ELODIE])).toEqual(['j', 'e']);
  });

  it('ignores an address and a text without mention', () => {
    expect(mentioned('moi@Sam.fr', [SAM])).toEqual([]);
    expect(mentioned('Un film', [SAM])).toEqual([]);
  });
});

describe('splitMentions', () => {
  it('cuts the text at its mentions', () => {
    expect(splitMentions('Avec @Camille ce soir', [CAMILLE])).toEqual([
      { text: 'Avec ', mention: false },
      { text: '@Camille', mention: true },
      { text: ' ce soir', mention: false },
    ]);
  });

  it('leaves a text without mention whole', () => {
    expect(splitMentions('Un film', [CAMILLE])).toEqual([{ text: 'Un film', mention: false }]);
  });
});
