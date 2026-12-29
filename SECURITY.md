# Security

Report vulnerabilities privately to the repository owner.

Downloads are restricted to public releases under the configured Chandan Labs GitHub account. HTTPS redirects are restricted to GitHub and its release asset hosts. Available GitHub digests and release SHA-256 manifests are checked independently. A matching hash proves integrity relative to the supplied value and does not establish publisher identity.

Windows Authenticode status is shown after download. Invalid signatures are rejected for installer execution. Unsigned or unverified packages require explicit risk acceptance. No downloaded program is launched automatically. Windows security prompts remain enabled.

ZIP extraction creates a new destination and rejects traversal, links, duplicate names, oversized archives, and existing destinations. Cache cleanup verifies recorded paths and hashes. Removing a library record leaves files intact.

The distributed installer may be unsigned. Validate the published checksum and review Windows prompts before installation.
