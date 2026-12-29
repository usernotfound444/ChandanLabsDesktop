import { describe, expect, it } from 'vitest';
import { bytes, newer, packageAsset } from './utils';
describe('display and version helpers', () => {
  it('formats sizes', () => { expect(bytes(1024)).toBe('1.0 KB'); expect(bytes(undefined)).toBe('Unknown'); });
  it('compares stable and prerelease versions', () => { expect(newer('v2.0.0','1.9.9')).toBe(true); expect(newer('1.0.0-beta.2','1.0.0')).toBe(false); expect(newer('1.0.0','1.0.0-rc.1')).toBe(true); expect(newer('1.0.0-beta.10','1.0.0-beta.2')).toBe(true); });
  it('selects only supported packages', () => { expect(packageAsset([{name:'SHA256SUMS.txt'},{name:'app.zip'}])?.name).toBe('app.zip'); });
});
