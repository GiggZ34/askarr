import type { Schemas } from '@/api/client';

export type Invitation = Schemas['Invitation'];

/** A line between the messages: someone invited, or their answer. */
export type InvitationNote =
  | { key: string; at: string; kind: 'sent'; name: string; pending: boolean }
  | { key: string; at: string; kind: 'accepted' | 'refused'; name: string };

/** The lines the invitations of a conversation add to it, each at its moment. */
export function invitationNotes(invitations: Invitation[], nameOf: (person: Invitation['person']) => string): InvitationNote[] {
  const notes: InvitationNote[] = [];
  for (const invitation of invitations) {
    const name = nameOf(invitation.person);
    const id = invitation.person.id;
    notes.push({ key: `sent:${id}`, at: invitation.invitedAt, kind: 'sent', name, pending: invitation.status === 'pending' });
    if (invitation.status !== 'pending' && invitation.answeredAt) {
      notes.push({ key: `${invitation.status}:${id}`, at: invitation.answeredAt, kind: invitation.status, name });
    }
  }
  return notes;
}

/**
 * The messages and the notes in the order they happened. A note goes after the
 * messages written before it, or at the same moment: an invitation is made by the
 * message that mentions the person.
 */
export function inOrder<M extends { createdAt: string }>(
  messages: M[],
  notes: InvitationNote[],
): ({ message: M } | { note: InvitationNote })[] {
  const sorted = [...notes].sort((a, b) => a.at.localeCompare(b.at));
  const merged: ({ message: M } | { note: InvitationNote })[] = [];
  let next = 0;
  for (const message of messages) {
    while (next < sorted.length && Date.parse(sorted[next].at) < Date.parse(message.createdAt)) {
      merged.push({ note: sorted[next] });
      next += 1;
    }
    merged.push({ message });
  }
  // The answer to a message that mentions someone is written at the same moment: the
  // note comes after the pair.
  for (; next < sorted.length; next += 1) merged.push({ note: sorted[next] });
  return merged;
}

/** The invitation of this person, when it waits for their answer. */
export function myPendingInvitation(invitations: Invitation[] | undefined, myId: string | undefined): Invitation | undefined {
  return invitations?.find((invitation) => invitation.person.id === myId && invitation.status === 'pending');
}
