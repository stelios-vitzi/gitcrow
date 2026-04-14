<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { CheckCircle2, Github, Gitlab, Pencil, Server, Trash2 } from "lucide-vue-next";
import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useTheme, type ThemePreference } from "../composables/useTheme";
import { loadCommitIdentityPreview } from "../stores/repoWorkspace";
import {
  activeLocalAccountId,
  addGitAccount,
  addLocalAccount,
  defaultHostForProvider,
  gitAccounts,
  loadUserProfile,
  localAccounts,
  persistGitAccounts,
  persistLocalAccounts,
  persistUserProfile,
  removeLocalAccount,
  userProfile,
} from "../stores/userProfile";
import {
  closeWindowPrefsModal,
  openWindowPrefsModal,
  windowPrefsModalOpen,
} from "../stores/windowPrefsModal";

const { t } = useI18n();
const maximized = ref(false);
const prefsMenuKeys = ["general", "appearance", "accounts", "ssh", "git", "advanced"] as const;
const selectedPrefsMenu = ref<(typeof prefsMenuKeys)[number]>("general");
const selectedPrefsLabel = computed(() => t(`windowPrefs.menu.${selectedPrefsMenu.value}`));
const { preference, setPreference } = useTheme();
const appVersion = ref("—");
const gitReadLoading = ref(false);
const gitReadError = ref("");
const gitReadLoaded = ref(false);
const gitSaveLoading = ref(false);
const gitSaveMessage = ref("");
const gitSaveError = ref("");
const localAccountEditState = ref<Record<string, boolean>>({});
const linkedProviders = ["github", "gitlab", "bitbucket", "other"] as const;
type LinkedProviderKey = (typeof linkedProviders)[number];
type LinkedAuthMethod = "token" | "ssh";
const selectedLinkedProvider = ref<LinkedProviderKey>("github");
const linkedForm = ref<{
  host: string;
  username: string;
  email: string;
  authMethod: LinkedAuthMethod;
  token: string;
  secretStored: boolean;
}>({
  host: defaultHostForProvider("github"),
  username: "",
  email: "",
  authMethod: "token",
  token: "",
  secretStored: false,
});
const sshKeys = ref<
  Array<{ name: string; publicKeyPath: string; algorithm: string; publicKey: string }>
>([]);
const sshLoading = ref(false);
const sshError = ref("");
const sshGenLoading = ref(false);
const sshGenKeyName = ref("id_ed25519_vijigit");
const sshGenComment = ref("");
const sshGenPassphrase = ref("");

function newAccountId(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === "function") return c.randomUUID();
  return `acc-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}

watch(windowPrefsModalOpen, (open) => {
  if (!open) {
    gitReadLoading.value = false;
    return;
  }
  selectedPrefsMenu.value = "general";
  void loadAppVersion();
  gitReadLoaded.value = false;
  gitReadLoading.value = false;
  gitReadError.value = "";
  gitSaveMessage.value = "";
  gitSaveError.value = "";
});

watch(selectedPrefsMenu, (next) => {
  if (next === "accounts") {
    void loadGitReadOnlyData();
    return;
  }
  if (next === "ssh") {
    void loadSshKeys();
  }
});

function selectPrefsTab(menuKey: (typeof prefsMenuKeys)[number]) {
  selectedPrefsMenu.value = menuKey;
}

const win = getCurrentWindow();

/**
 * No `onResized` subscription: the first event can still run while the OS is starting a drag, and
 * `isMaximized()` IPC competes with native move. Sync on load, after our maximize button, and when
 * restoring from minimized (wrong icon after Aero snap alone is a rare tradeoff).
 */
async function syncMaximized() {
  try {
    maximized.value = await win.isMaximized();
  } catch {
    maximized.value = false;
  }
}

async function loadAppVersion() {
  try {
    appVersion.value = await invoke<string>("get_app_version");
  } catch {
    appVersion.value = "—";
  }
}

onMounted(() => {
  void syncMaximized();
});

function onMinimize() {
  void win.minimize();
}

function openPrefsModal() {
  openWindowPrefsModal();
}

function closePrefsModal() {
  closeWindowPrefsModal();
}

function onThemeChange(ev: Event) {
  const next = (ev.target as HTMLSelectElement).value as ThemePreference;
  void setPreference(next);
}

async function debugUi(scope: string, message: string, isError = false) {
  const line = `[accounts] ${message}`;
  if (isError) console.error(line);
  else console.log(line);
  try {
    await invoke("debug_log", { scope, message: line, isError });
  } catch {
    // ignore logging transport failures
  }
}

async function loadGitReadOnlyData() {
  if (gitReadLoaded.value || gitReadLoading.value) {
    void debugUi("prefs.load.skip", `skip loaded=${gitReadLoaded.value} loading=${gitReadLoading.value}`);
    return;
  }
  gitReadLoading.value = true;
  gitReadError.value = "";
  void debugUi("prefs.load.start", "loading user profile + accounts");
  try {
    await loadUserProfile();
    const firstProvider = (gitAccounts.value[0]?.provider as LinkedProviderKey | undefined) ?? "github";
    onSelectLinkedProvider(firstProvider);
    void debugUi(
      "prefs.load.success",
      `loaded local=${localAccounts.value.length} linked=${gitAccounts.value.length}`,
    );
  } catch (e) {
    gitReadError.value = String(e);
    void debugUi("prefs.load.error", String(e), true);
  } finally {
    gitReadLoading.value = false;
    gitReadLoaded.value = true;
    void debugUi("prefs.load.done", `loaded=${gitReadLoaded.value} loading=${gitReadLoading.value}`);
  }
}

function onAddGitAccount() {
  void debugUi(
    "prefs.add-linked.click",
    `clicked loaded=${gitReadLoaded.value} loading=${gitReadLoading.value} saving=${gitSaveLoading.value} before=${gitAccounts.value.length}`,
  );
  if (!gitReadLoaded.value || gitReadLoading.value || gitSaveLoading.value) {
    void debugUi("prefs.add-linked.blocked", "guard blocked action", true);
    return;
  }
  gitSaveMessage.value = "";
  gitSaveError.value = "";
  try {
    addGitAccount();
    void debugUi("prefs.add-linked.success", `after=${gitAccounts.value.length}`);
  } catch (e) {
    gitSaveError.value = String(e);
    void debugUi("prefs.add-linked.error", String(e), true);
  }
}

const verifiedProviders = computed(() => {
  const out = new Set<string>();
  for (const acc of gitAccounts.value) {
    const hasBase = acc.provider && acc.host.trim() && acc.username.trim();
    const hasAuth = acc.authMethod === "ssh" || acc.secretStored;
    if (hasBase && hasAuth) out.add(acc.provider);
  }
  return out;
});

function onSelectLinkedProvider(provider: LinkedProviderKey) {
  selectedLinkedProvider.value = provider;
  const existing = gitAccounts.value.find((a) => a.provider === provider);
  if (existing) {
    linkedForm.value = {
      host: existing.host ?? "",
      username: existing.username ?? "",
      email: existing.email ?? "",
      authMethod: existing.authMethod === "ssh" ? "ssh" : "token",
      token: "",
      secretStored: !!existing.secretStored,
    };
    return;
  }
  linkedForm.value = {
    host: defaultHostForProvider(provider),
    username: "",
    email: "",
    authMethod: "token",
    token: "",
    secretStored: false,
  };
}

async function onSaveLinkedProvider() {
  if (!gitReadLoaded.value || gitReadLoading.value || gitSaveLoading.value) return;
  const provider = selectedLinkedProvider.value;
  const host = linkedForm.value.host.trim();
  const username = linkedForm.value.username.trim();
  const email = linkedForm.value.email.trim();
  const authMethod = linkedForm.value.authMethod;
  const token = linkedForm.value.token.trim();
  if (!host || !username) {
    gitSaveError.value = t("prefs.linkedProviderRequired");
    return;
  }
  if (authMethod === "token" && !linkedForm.value.secretStored && !token) {
    gitSaveError.value = t("prefs.linkedProviderTokenRequired");
    return;
  }
  gitSaveLoading.value = true;
  gitSaveMessage.value = "";
  gitSaveError.value = "";
  try {
    const idx = gitAccounts.value.findIndex((a) => a.provider === provider);
    const next = {
      id: gitAccounts.value[idx]?.id ?? newAccountId(),
      provider,
      host,
      username,
      email: email || null,
      authMethod,
      secretStored: authMethod === "ssh" ? false : linkedForm.value.secretStored,
    };
    if (authMethod === "token" && token) {
      await invoke("set_git_account_secret", { accountId: next.id, secret: token });
      next.secretStored = true;
    }
    if (authMethod === "ssh") {
      await invoke("delete_git_account_secret", { accountId: next.id });
      next.secretStored = false;
    }
    if (idx >= 0) {
      gitAccounts.value[idx] = next;
    } else {
      gitAccounts.value.push(next);
    }
    await persistGitAccounts();
    await loadCommitIdentityPreview();
    linkedForm.value.token = "";
    linkedForm.value.secretStored = next.secretStored;
    gitSaveMessage.value = t("windowPrefs.git.accountsSaved");
  } catch (e) {
    gitSaveError.value = String(e);
  } finally {
    gitSaveLoading.value = false;
  }
}

async function loadSshKeys() {
  if (sshLoading.value) return;
  sshLoading.value = true;
  sshError.value = "";
  try {
    sshKeys.value = await invoke("get_ssh_keys");
  } catch (e) {
    sshError.value = String(e);
  } finally {
    sshLoading.value = false;
  }
}

async function onGenerateSshKey() {
  if (sshGenLoading.value) return;
  const keyName = sshGenKeyName.value.trim();
  if (!keyName) {
    sshError.value = t("windowPrefs.ssh.keyNameRequired");
    return;
  }
  sshGenLoading.value = true;
  sshError.value = "";
  try {
    await invoke("generate_ssh_key", {
      keyName,
      comment: sshGenComment.value.trim() || null,
      passphrase: sshGenPassphrase.value,
    });
    sshGenPassphrase.value = "";
    await loadSshKeys();
  } catch (e) {
    sshError.value = String(e);
  } finally {
    sshGenLoading.value = false;
  }
}

async function onSaveGitAccounts() {
  if (!gitReadLoaded.value || gitReadLoading.value || gitSaveLoading.value) return;
  gitSaveLoading.value = true;
  gitSaveMessage.value = "";
  gitSaveError.value = "";
  try {
    const active = localAccounts.value.find((a) => a.id === activeLocalAccountId.value) ?? null;
    if (active) {
      userProfile.value = {
        name: active.name.trim(),
        email: (active.email ?? "").trim(),
      };
    }
    await persistLocalAccounts();
    await persistUserProfile();
    await persistGitAccounts();
    await loadCommitIdentityPreview();
    gitSaveMessage.value = t("windowPrefs.git.accountsSaved");
  } catch (e) {
    gitSaveError.value = String(e);
  } finally {
    gitSaveLoading.value = false;
  }
}

function onAddLocalAccount() {
  void debugUi(
    "prefs.add-local.click",
    `clicked loaded=${gitReadLoaded.value} loading=${gitReadLoading.value} saving=${gitSaveLoading.value} before=${localAccounts.value.length}`,
  );
  if (!gitReadLoaded.value || gitReadLoading.value || gitSaveLoading.value) {
    void debugUi("prefs.add-local.blocked", "guard blocked action", true);
    return;
  }
  try {
    addLocalAccount();
    const added = localAccounts.value[localAccounts.value.length - 1];
    if (added) {
      localAccountEditState.value = {
        ...localAccountEditState.value,
        [added.id]: true,
      };
    }
    void debugUi("prefs.add-local.success", `after=${localAccounts.value.length}`);
  } catch (e) {
    gitSaveError.value = String(e);
    void debugUi("prefs.add-local.error", String(e), true);
  }
}

function onRemoveLocalAccount(index: number) {
  if (!gitReadLoaded.value || gitReadLoading.value || gitSaveLoading.value) return;
  const id = localAccounts.value[index]?.id;
  if (id) {
    const next = { ...localAccountEditState.value };
    delete next[id];
    localAccountEditState.value = next;
  }
  removeLocalAccount(index);
}

function isEditingLocalAccount(id: string): boolean {
  return localAccountEditState.value[id] === true;
}

function onEditLocalAccount(id: string) {
  localAccountEditState.value = { ...localAccountEditState.value, [id]: true };
}

async function onSaveLocalAccount(acc: { id: string; name: string; email: string | null }) {
  if (!gitReadLoaded.value || gitReadLoading.value || gitSaveLoading.value) return;
  const name = acc.name.trim();
  if (!name) {
    gitSaveError.value = t("prefs.localAccountNameRequired");
    return;
  }
  gitSaveLoading.value = true;
  gitSaveMessage.value = "";
  gitSaveError.value = "";
  try {
    acc.name = name;
    acc.email = (acc.email ?? "").trim() || null;
    if (activeLocalAccountId.value === acc.id) {
      userProfile.value = {
        name: acc.name,
        email: acc.email ?? "",
      };
      await persistUserProfile();
    }
    await persistLocalAccounts();
    await loadCommitIdentityPreview();
    const next = { ...localAccountEditState.value };
    delete next[acc.id];
    localAccountEditState.value = next;
    gitSaveMessage.value = t("windowPrefs.git.accountsSaved");
  } catch (e) {
    gitSaveError.value = String(e);
  } finally {
    gitSaveLoading.value = false;
  }
}

async function onToggleMaximize() {
  await win.toggleMaximize();
  await syncMaximized();
}

function onClose() {
  void (async () => {
    try {
      await invoke("quit_app");
    } catch {
      await win.close();
    }
  })();
}
</script>

<template>
  <div class="flex h-full shrink-0 items-stretch text-zinc-600 dark:text-neutral-400">
    <button
      type="button"
      class="flex h-full w-[46px] shrink-0 items-center justify-center border-0 bg-transparent transition-colors hover:bg-zinc-200/90 dark:hover:bg-white/10"
      :title="t('windowPrefs.open')"
      :aria-label="t('windowPrefs.open')"
      @click="openPrefsModal"
    >
      <svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 24 24" aria-hidden="true">
        <path
          fill="currentColor"
          d="M19.43 12.98a7.94 7.94 0 0 0 .05-.98a7.94 7.94 0 0 0-.05-.98l2.11-1.65a.5.5 0 0 0 .12-.64l-2-3.46a.5.5 0 0 0-.6-.22l-2.49 1a7.28 7.28 0 0 0-1.69-.98l-.38-2.65a.5.5 0 0 0-.5-.42h-4a.5.5 0 0 0-.49.42l-.38 2.65a7.28 7.28 0 0 0-1.69.98l-2.49-1a.5.5 0 0 0-.6.22l-2 3.46a.5.5 0 0 0 .12.64l2.11 1.65A7.94 7.94 0 0 0 4.52 12a7.94 7.94 0 0 0 .05.98l-2.11 1.65a.5.5 0 0 0-.12.64l2 3.46a.5.5 0 0 0 .6.22l2.49-1c.53.4 1.1.73 1.69.98l.38 2.65a.5.5 0 0 0 .49.42h4a.5.5 0 0 0 .5-.42l.38-2.65c.59-.25 1.16-.58 1.69-.98l2.49 1a.5.5 0 0 0 .6-.22l2-3.46a.5.5 0 0 0-.12-.64zm-7.43 2.52a3.5 3.5 0 1 1 0-7a3.5 3.5 0 0 1 0 7"
        />
      </svg>
    </button>
    <button
      type="button"
      class="flex h-full w-[46px] shrink-0 items-center justify-center border-0 bg-transparent transition-colors hover:bg-zinc-200/90 dark:hover:bg-white/10"
      :title="t('window.minimize')"
      :aria-label="t('window.minimize')"
      @click="onMinimize"
    >
      <svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <path fill="currentColor" d="M0 6.75h12v-1.5H0z" />
      </svg>
    </button>
    <button
      type="button"
      class="flex h-full w-[46px] shrink-0 items-center justify-center border-0 bg-transparent transition-colors hover:bg-zinc-200/90 dark:hover:bg-white/10"
      :title="maximized ? t('window.restore') : t('window.maximize')"
      :aria-label="maximized ? t('window.restore') : t('window.maximize')"
      @click="onToggleMaximize"
    >
      <!-- maximize -->
      <svg
        v-if="!maximized"
        xmlns="http://www.w3.org/2000/svg"
        width="12"
        height="12"
        viewBox="0 0 12 12"
        aria-hidden="true"
      >
        <path
          fill="none"
          stroke="currentColor"
          stroke-width="1.25"
          d="M2.5 2.5h7v7h-7z"
        />
      </svg>
      <!-- restore -->
      <svg
        v-else
        xmlns="http://www.w3.org/2000/svg"
        width="12"
        height="12"
        viewBox="0 0 12 12"
        aria-hidden="true"
      >
        <path
          fill="none"
          stroke="currentColor"
          stroke-width="1.25"
          d="M4 1.5h6.5v6.5H4zM1.5 4h6.5v6.5H1.5z"
        />
      </svg>
    </button>
    <button
      type="button"
      class="flex h-full w-[46px] shrink-0 items-center justify-center border-0 bg-transparent transition-colors hover:bg-red-600 hover:text-white dark:hover:bg-red-600 dark:hover:text-white"
      :title="t('window.close')"
      :aria-label="t('window.close')"
      @click="onClose"
    >
      <svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <path
          fill="currentColor"
          d="M6.94 6L11.47 1.47 10.53.53 6 5.06 1.47.53.53 1.47 5.06 6 .53 10.53l.94.94L6 6.94l4.53 4.53.94-.94L6.94 6z"
        />
      </svg>
    </button>
  </div>

  <Teleport to="body">
    <div
      v-if="windowPrefsModalOpen"
      class="fixed inset-0 z-[120] flex items-center justify-center bg-black/55 px-4 py-6"
      role="dialog"
      aria-modal="true"
      :aria-label="t('windowPrefs.title')"
      @click.self="closePrefsModal"
    >
      <div class="flex h-[min(84vh,620px)] w-[min(920px,94vw)] flex-col overflow-hidden rounded-xl border border-zinc-200 bg-white shadow-2xl dark:border-white/10 dark:bg-[#171c23]">
        <div class="flex h-12 shrink-0 items-center justify-between border-b border-zinc-200 px-4 dark:border-white/10">
          <h2 class="text-sm font-semibold text-zinc-900 dark:text-neutral-100">
            {{ t("windowPrefs.title") }}
          </h2>
          <button
            type="button"
            class="rounded-md px-2 py-1 text-sm text-zinc-600 transition-colors hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/10"
            :aria-label="t('windowPrefs.close')"
            @click="closePrefsModal"
          >
            {{ t("windowPrefs.close") }}
          </button>
        </div>
        <div class="flex min-h-0 flex-1">
          <aside class="flex w-56 shrink-0 flex-col gap-1 border-r border-zinc-200 bg-zinc-50 p-2 dark:border-white/10 dark:bg-[#121720]">
            <button
              v-for="menuKey in prefsMenuKeys"
              :key="menuKey"
              type="button"
              class="rounded-md px-3 py-2 text-left text-sm transition-colors"
              :class="
                selectedPrefsMenu === menuKey
                  ? 'bg-zinc-200 text-zinc-900 dark:bg-white/15 dark:text-neutral-100'
                  : 'text-zinc-700 hover:bg-zinc-200/75 dark:text-neutral-300 dark:hover:bg-white/10'
              "
              @click.stop="selectPrefsTab(menuKey)"
            >
              {{ t(`windowPrefs.menu.${menuKey}`) }}
            </button>
          </aside>
          <section class="min-w-0 flex-1 overflow-auto p-6">
            <h3 class="text-lg font-semibold text-zinc-900 dark:text-neutral-100">
              {{ selectedPrefsLabel }}
            </h3>
            <div
              v-if="selectedPrefsMenu === 'general'"
              class="mt-5 max-w-2xl space-y-5 text-sm text-zinc-700 dark:text-neutral-300"
            >
              <div>
                <label
                  class="mb-1.5 block text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:text-neutral-400"
                  for="prefs-theme-mode"
                >
                  {{ t("windowPrefs.general.themeLabel") }}
                </label>
                <select
                  id="prefs-theme-mode"
                  :value="preference"
                  class="w-full rounded-md border border-zinc-300 bg-white px-3 py-2 text-sm text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400"
                  @change="onThemeChange"
                >
                  <option value="system">{{ t("theme.system") }}</option>
                  <option value="light">{{ t("theme.light") }}</option>
                  <option value="dark">{{ t("theme.dark") }}</option>
                </select>
                <p class="mt-2 text-xs text-zinc-500 dark:text-neutral-400">
                  {{ t("windowPrefs.general.themeHint") }}
                </p>
              </div>

              <div class="rounded-md border border-zinc-200 bg-zinc-50 p-3 dark:border-white/10 dark:bg-white/5">
                <p class="text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:text-neutral-400">
                  {{ t("windowPrefs.general.shortcutsTitle") }}
                </p>
                <p class="mt-2 text-xs text-zinc-600 dark:text-neutral-300">
                  {{ t("windowPrefs.general.shortcutsOpenPrefs") }}
                </p>
              </div>

              <div>
                <p class="text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:text-neutral-400">
                  {{ t("windowPrefs.general.versionLabel") }}
                </p>
                <p class="mt-2 font-mono text-sm text-zinc-800 dark:text-neutral-200">{{ appVersion }}</p>
              </div>
            </div>

            <div v-else-if="selectedPrefsMenu === 'accounts'" class="mt-5 max-w-2xl space-y-4">
              <p class="text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:text-neutral-400">
                {{ t("prefs.localAccounts") }}
              </p>
              <p class="text-sm leading-6 text-zinc-600 dark:text-neutral-300">
                {{ t("prefs.localAccountsHint") }}
              </p>
              <div
                class="rounded-md border border-zinc-200 bg-zinc-50 p-4 text-xs text-zinc-700 dark:border-white/10 dark:bg-white/5 dark:text-neutral-300"
              >
                <p v-if="gitReadLoading">{{ t("windowPrefs.git.readLoading") }}</p>
                <p v-else-if="gitReadError" class="text-red-700 dark:text-red-300">{{ gitReadError }}</p>
                <template v-else>
                  <div
                    v-if="!localAccounts.length"
                    class="rounded-md border border-dashed border-zinc-300 bg-white/70 px-3 py-2 text-xs text-neutral-600 dark:border-white/15 dark:bg-white/5 dark:text-neutral-400"
                  >
                    {{ t("prefs.localAccountsEmpty") }}
                  </div>
                  <ul v-else class="space-y-2">
                    <li
                      v-for="(acc, idx) in localAccounts"
                      :key="acc.id"
                      class="rounded-md border border-zinc-200 bg-white/70 px-2.5 py-2 dark:border-white/10 dark:bg-white/5"
                    >
                      <template v-if="isEditingLocalAccount(acc.id)">
                        <label class="mb-2 flex items-center gap-2 text-[11px] text-zinc-600 dark:text-neutral-300">
                          <input
                            type="radio"
                            :checked="activeLocalAccountId === acc.id"
                            @change="activeLocalAccountId = acc.id"
                          />
                          {{ t("prefs.localAccountUseForCommits") }}
                        </label>
                        <div class="grid gap-2 sm:grid-cols-2">
                          <input
                            v-model="acc.name"
                            type="text"
                            class="w-full rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-xs text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400"
                            :placeholder="t('prefs.userNamePlaceholder')"
                          />
                          <input
                            :value="acc.email ?? ''"
                            type="email"
                            class="w-full rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-xs text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400"
                            :placeholder="t('prefs.userEmailPlaceholder')"
                            @input="acc.email = ($event.target as HTMLInputElement).value.trim() || null"
                          />
                        </div>
                        <div class="mt-2 flex justify-end gap-2">
                          <button
                            type="button"
                            class="rounded-md bg-zinc-900 px-2 py-1 text-[11px] font-medium text-white transition-colors hover:bg-zinc-700 disabled:opacity-50 dark:bg-neutral-200 dark:text-neutral-900 dark:hover:bg-white"
                            :disabled="gitSaveLoading"
                            @click="onSaveLocalAccount(acc)"
                          >
                            {{ t("prefs.save") }}
                          </button>
                          <button
                            type="button"
                            class="rounded-md border border-zinc-300 bg-white px-2 py-1 text-[11px] font-medium text-zinc-800 transition-colors hover:bg-zinc-100 disabled:opacity-50 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:hover:bg-white/10"
                            :disabled="gitSaveLoading"
                            @click="onRemoveLocalAccount(idx)"
                          >
                            {{ t("prefs.removeAccount") }}
                          </button>
                        </div>
                      </template>
                      <template v-else>
                        <div class="flex items-center justify-between gap-2">
                          <label class="min-w-0 flex items-center gap-2">
                            <input
                              type="radio"
                              :checked="activeLocalAccountId === acc.id"
                              @change="activeLocalAccountId = acc.id"
                            />
                            <span class="truncate text-xs text-zinc-700 dark:text-neutral-300">
                              {{ acc.name || "—" }}
                              <span class="text-zinc-500 dark:text-neutral-400">&lt;{{ acc.email || "—" }}&gt;</span>
                            </span>
                          </label>
                          <div class="flex items-center gap-1">
                            <button
                              type="button"
                              class="rounded p-1 text-zinc-600 transition-colors hover:bg-zinc-100 hover:text-zinc-900 disabled:opacity-50 dark:text-neutral-300 dark:hover:bg-white/10 dark:hover:text-white"
                              :title="t('prefs.editAccount')"
                              :aria-label="t('prefs.editAccount')"
                              :disabled="gitSaveLoading"
                              @click="onEditLocalAccount(acc.id)"
                            >
                              <Pencil class="h-3.5 w-3.5" />
                            </button>
                            <button
                              type="button"
                              class="rounded p-1 text-zinc-600 transition-colors hover:bg-zinc-100 hover:text-red-600 disabled:opacity-50 dark:text-neutral-300 dark:hover:bg-white/10 dark:hover:text-red-400"
                              :title="t('prefs.removeAccount')"
                              :aria-label="t('prefs.removeAccount')"
                              :disabled="gitSaveLoading"
                              @click="onRemoveLocalAccount(idx)"
                            >
                              <Trash2 class="h-3.5 w-3.5" />
                            </button>
                          </div>
                        </div>
                      </template>
                    </li>
                  </ul>
                  <div class="mt-3 flex flex-wrap gap-2">
                    <button
                      type="button"
                      class="rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-xs font-medium text-zinc-800 transition-colors hover:bg-zinc-100 disabled:opacity-50 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:hover:bg-white/10"
                      :disabled="gitSaveLoading"
                      @click="onAddLocalAccount"
                    >
                      {{ t("prefs.addLocalAccount") }}
                    </button>
                  </div>
                </template>
              </div>

              <div
                class="rounded-md border border-zinc-200 bg-zinc-50 p-4 text-xs text-zinc-700 dark:border-white/10 dark:bg-white/5 dark:text-neutral-300"
              >
                <p class="text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:text-neutral-400">
                  {{ t("prefs.linkedAccounts") }}
                </p>
                <p class="mt-2 text-sm leading-6 text-zinc-600 dark:text-neutral-300">
                  {{ t("prefs.hostedAccountsHint") }}
                </p>
                <div class="mt-3 grid grid-cols-2 gap-2 sm:grid-cols-4">
                  <button
                    v-for="provider in linkedProviders"
                    :key="provider"
                    type="button"
                    class="relative rounded-md border p-2 transition-colors"
                    :class="
                      selectedLinkedProvider === provider
                        ? 'border-violet-400 bg-violet-50 dark:border-violet-400/70 dark:bg-violet-500/10'
                        : 'border-zinc-200 bg-white hover:bg-zinc-50 dark:border-white/10 dark:bg-[#10151d] dark:hover:bg-white/10'
                    "
                    @click="onSelectLinkedProvider(provider)"
                  >
                    <CheckCircle2
                      v-if="verifiedProviders.has(provider)"
                      class="absolute right-1.5 top-1.5 h-3.5 w-3.5 text-emerald-600 dark:text-emerald-400"
                    />
                    <div class="flex items-center justify-center">
                      <Github v-if="provider === 'github'" class="h-5 w-5" />
                      <Gitlab v-else-if="provider === 'gitlab'" class="h-5 w-5" />
                      <span
                        v-else-if="provider === 'bitbucket'"
                        class="inline-flex h-5 w-5 items-center justify-center rounded bg-sky-600 text-[10px] font-bold text-white"
                      >
                        BB
                      </span>
                      <Server v-else class="h-5 w-5" />
                    </div>
                    <p class="mt-1 text-[11px] font-medium">
                      {{ t(`prefs.accountProvider.${provider}`) }}
                    </p>
                  </button>
                </div>

                <div class="mt-4 rounded-md border border-zinc-200 bg-white p-3 dark:border-white/10 dark:bg-[#10151d]">
                  <p class="text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:text-neutral-400">
                    {{ t(`prefs.accountProvider.${selectedLinkedProvider}`) }}
                  </p>
                  <div class="mt-2 grid gap-2 sm:grid-cols-3">
                    <input
                      v-model="linkedForm.host"
                      type="text"
                      class="w-full rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-xs text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400"
                      :placeholder="t('prefs.accountHostPlaceholder')"
                    />
                    <input
                      v-model="linkedForm.username"
                      type="text"
                      class="w-full rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-xs text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400"
                      :placeholder="t('prefs.accountUsername')"
                    />
                    <input
                      v-model="linkedForm.email"
                      type="email"
                      class="w-full rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-xs text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400"
                      :placeholder="t('prefs.accountEmailPlaceholder')"
                    />
                  </div>
                  <div class="mt-2 grid gap-2 sm:grid-cols-3">
                    <select
                      v-model="linkedForm.authMethod"
                      class="w-full rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-xs text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400"
                    >
                      <option value="token">{{ t("prefs.authMethodToken") }}</option>
                      <option value="ssh">{{ t("prefs.authMethodSsh") }}</option>
                    </select>
                    <input
                      v-if="linkedForm.authMethod === 'token'"
                      v-model="linkedForm.token"
                      type="password"
                      class="w-full rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-xs text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400 sm:col-span-2"
                      :placeholder="linkedForm.secretStored ? t('prefs.tokenStoredPlaceholder') : t('prefs.tokenPlaceholder')"
                    />
                    <p
                      v-else
                      class="rounded-md border border-zinc-200 bg-zinc-50 px-2 py-1.5 text-[11px] text-zinc-600 dark:border-white/10 dark:bg-white/5 dark:text-neutral-300 sm:col-span-2"
                    >
                      {{ t("prefs.sshAuthHint") }}
                    </p>
                  </div>
                  <div class="mt-3 flex justify-end">
                    <button
                      type="button"
                      class="rounded-md bg-zinc-900 px-3 py-1.5 text-xs font-medium text-white transition-colors hover:bg-zinc-700 disabled:opacity-50 dark:bg-neutral-200 dark:text-neutral-900 dark:hover:bg-white"
                      :disabled="gitReadLoading || gitSaveLoading"
                      @click="onSaveLinkedProvider"
                    >
                      {{
                        gitSaveLoading
                          ? t("windowPrefs.git.accountsSaving")
                          : t("windowPrefs.git.saveAccounts")
                      }}
                    </button>
                  </div>
                </div>
                <p
                  v-if="linkedForm.authMethod === 'token' && linkedForm.secretStored"
                  class="mt-2 text-emerald-700 dark:text-emerald-300"
                >
                  {{ t("prefs.tokenStoredSuccess") }}
                </p>
                <p v-if="gitSaveError" class="mt-2 text-red-700 dark:text-red-300">{{ gitSaveError }}</p>
                <p
                  v-if="gitSaveMessage"
                  class="mt-2 text-emerald-700 dark:text-emerald-300"
                >
                  {{ gitSaveMessage }}
                </p>
              </div>
            </div>

            <div v-else-if="selectedPrefsMenu === 'git'" class="mt-5 max-w-2xl">
              <p class="text-sm leading-6 text-zinc-600 dark:text-neutral-300">
                {{ t("windowPrefs.content.git") }}
              </p>
            </div>

            <div v-else-if="selectedPrefsMenu === 'ssh'" class="mt-5 max-w-2xl space-y-4">
              <div class="rounded-md border border-zinc-200 bg-zinc-50 p-4 dark:border-white/10 dark:bg-white/5">
                <p class="text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:text-neutral-400">
                  {{ t("windowPrefs.ssh.title") }}
                </p>
                <p class="mt-2 text-sm leading-6 text-zinc-600 dark:text-neutral-300">
                  {{ t("windowPrefs.ssh.hint") }}
                </p>
                <p v-if="sshLoading" class="mt-2 text-xs text-zinc-500 dark:text-neutral-400">
                  {{ t("windowPrefs.ssh.loading") }}
                </p>
                <p v-else-if="!sshKeys.length" class="mt-2 text-xs text-zinc-500 dark:text-neutral-400">
                  {{ t("windowPrefs.ssh.empty") }}
                </p>
                <ul v-else class="mt-2 space-y-2">
                  <li
                    v-for="k in sshKeys"
                    :key="k.publicKeyPath"
                    class="rounded border border-zinc-200 bg-white px-2 py-1.5 text-xs dark:border-white/10 dark:bg-[#10151d]"
                  >
                    <p class="font-mono text-zinc-800 dark:text-neutral-200">{{ k.name }} · {{ k.algorithm }}</p>
                    <p class="mt-1 truncate text-zinc-500 dark:text-neutral-400" :title="k.publicKeyPath">{{ k.publicKeyPath }}</p>
                  </li>
                </ul>
              </div>

              <div class="rounded-md border border-zinc-200 bg-zinc-50 p-4 dark:border-white/10 dark:bg-white/5">
                <p class="text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:text-neutral-400">
                  {{ t("windowPrefs.ssh.generateTitle") }}
                </p>
                <div class="mt-2 grid gap-2 sm:grid-cols-2">
                  <input
                    v-model="sshGenKeyName"
                    type="text"
                    class="w-full rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-xs text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400"
                    :placeholder="t('windowPrefs.ssh.keyNamePlaceholder')"
                  />
                  <input
                    v-model="sshGenComment"
                    type="text"
                    class="w-full rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-xs text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400"
                    :placeholder="t('windowPrefs.ssh.commentPlaceholder')"
                  />
                  <input
                    v-model="sshGenPassphrase"
                    type="password"
                    class="w-full rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-xs text-zinc-800 outline-none ring-zinc-400 transition focus:ring-1 dark:border-white/15 dark:bg-[#10151d] dark:text-neutral-200 dark:ring-neutral-400 sm:col-span-2"
                    :placeholder="t('windowPrefs.ssh.passphrasePlaceholder')"
                  />
                </div>
                <div class="mt-3 flex justify-end">
                  <button
                    type="button"
                    class="rounded-md bg-zinc-900 px-3 py-1.5 text-xs font-medium text-white transition-colors hover:bg-zinc-700 disabled:opacity-50 dark:bg-neutral-200 dark:text-neutral-900 dark:hover:bg-white"
                    :disabled="sshGenLoading"
                    @click="onGenerateSshKey"
                  >
                    {{ sshGenLoading ? t("windowPrefs.ssh.generating") : t("windowPrefs.ssh.generate") }}
                  </button>
                </div>
                <p v-if="sshError" class="mt-2 text-xs text-red-700 dark:text-red-300">{{ sshError }}</p>
              </div>
            </div>

            <p v-else class="mt-3 max-w-2xl text-sm leading-6 text-zinc-600 dark:text-neutral-300">
              {{ t(`windowPrefs.content.${selectedPrefsMenu}`) }}
            </p>
          </section>
        </div>
      </div>
    </div>
  </Teleport>
</template>
