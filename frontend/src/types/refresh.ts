export type RefreshStatus = {
  refreshing: boolean;
  completed: number;
  total: number;
  failed: number;
  error: boolean;
  last_updated_at: number | null;
  next_update_at: number | null;
};

export type RefreshResult =
  | { status: 'saved' | 'unregistered' }
  | { status: 'failed'; message: string };
