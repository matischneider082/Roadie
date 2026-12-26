/** The sound designer. Start with `Designer`; `designer.ts` has an example. */
export { Designer, type DesignerOptions, type DesignerState, type Phase } from './designer';
export type { AgUiEvent, CardKind, GenerativeCard, JsonPatchOp, PedalCardData, PedalSlot } from './agui';
export {
  SignInBridge,
  type KeyActionResult,
  type KeyProviderId,
  type KeyVaultProvider,
  type KeyVaultStatus,
  type SubscriptionAccount,
  type SubscriptionProviderId,
} from './signin';
export { BrowserVault, decryptVault, encryptVault, type VaultEnvelope, type VaultSecrets } from './vault';
export type { Heard, ModelInfo, Problem, ProblemKind, ProviderId, ProviderInfo, Reply, Turn } from './types';
