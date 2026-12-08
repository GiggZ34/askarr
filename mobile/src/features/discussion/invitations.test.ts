import { type Invitation, inOrder, invitationNotes, myPendingInvitation } from './invitations';

const camille = { id: 'camille', name: 'Camille' };
const sam = { id: 'sam', name: 'Sam' };
const invitations: Invitation[] = [
  { person: camille, status: 'pending', invitedAt: '2026-12-08T10:00:00Z', answeredAt: null },
  { person: sam, status: 'refused', invitedAt: '2026-12-08T10:00:00Z', answeredAt: '2026-12-08T11:00:00Z' },
];
const nameOf = (person: { name: string }) => person.name;

describe('invitations', () => {
  it('say who was invited, and their answer', () => {
    expect(invitationNotes(invitations, nameOf)).toEqual([
      { key: 'sent:camille', at: '2026-12-08T10:00:00Z', kind: 'sent', name: 'Camille', pending: true },
      { key: 'sent:sam', at: '2026-12-08T10:00:00Z', kind: 'sent', name: 'Sam', pending: false },
      { key: 'refused:sam', at: '2026-12-08T11:00:00Z', kind: 'refused', name: 'Sam' },
    ]);
  });

  it('go between the messages, at their moment', () => {
    const messages = [
      { id: 'a', createdAt: '2026-12-08T09:00:00Z' },
      { id: 'b', createdAt: '2026-12-08T10:00:00Z' },
      { id: 'c', createdAt: '2026-12-08T10:30:00Z' },
    ];
    const order = inOrder(messages, invitationNotes(invitations, nameOf)).map((item) =>
      'message' in item ? item.message.id : item.note.key,
    );
    expect(order).toEqual(['a', 'b', 'sent:camille', 'sent:sam', 'c', 'refused:sam']);
  });

  it('find the invitation waiting for this person', () => {
    expect(myPendingInvitation(invitations, 'camille')?.person.name).toBe('Camille');
    expect(myPendingInvitation(invitations, 'sam')).toBeUndefined();
    expect(myPendingInvitation(undefined, 'camille')).toBeUndefined();
  });
});
