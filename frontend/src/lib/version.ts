export const version = __APP_VERSION__;
export const commit = __APP_COMMIT__;

export const shortCommit = commit.slice(0, 7);

export const commitUrl = /^[0-9a-f]{7,40}$/i.test(commit)
  ? `https://github.com/frblo/dionysus/commit/${commit}`
  : null;

export const releaseUrl = /^v\d+\.\d+\.\d+$/.test(version)
  ? `https://github.com/frblo/dionysus/releases/tag/${version}`
  : null;
