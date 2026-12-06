/** A list read page after page, as an infinite query gives it. */
type PagedList = { hasNextPage: boolean; isFetchingNextPage: boolean; fetchNextPage: () => unknown };

/** At the end of a list: asks for the next page, unless one is on its way or none is left. */
export function fetchMore(list: PagedList): void {
  if (list.hasNextPage && !list.isFetchingNextPage) void list.fetchNextPage();
}
