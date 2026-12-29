# Registering the launcher with Microsoft

**Status:** the app was registered and the review form sent on 24 Dec 2026. The client ID is in `.cargo/config.toml`. Microsoft's sign-in service knows it, accepts `http://localhost` with any port and allows the code for another device. Mojang approved the app ID by email on 29 Dec 2026, five days after the form, and the sign-in with a real account goes through to the end. Nothing is left to do. The steps below stay as the record of how it was done, in the words of 24 Dec 2026.

This is story E1-9, and it is the one part of the project only you can do: it needs your Microsoft account and your agreement to Microsoft's terms. Do it now. The approval at the end is manual and has no promised turnaround, and real sign-in cannot be tested until it arrives.

Written on 24 Dec 2026. What I read and what I could not read is listed at the end.

## What you end up with

1. An **Application (client) ID**: a public identifier for the launcher. It is not a secret and ships inside the app.
2. **Approval for the Minecraft API**: without it, sign-in works up to the last step and then fails.

There is no client secret. A desktop app cannot keep one, and the launcher is built not to need it.

The hands-on part takes about half an hour. The waiting afterwards is the unknown.

## Step 1: get a directory for the app

Since June 2024, Microsoft no longer lets a personal Microsoft account register an app on its own. The app has to live in a directory (also called a tenant). Microsoft names two ways to get one:

- **Sign up for Azure** at `https://aka.ms/signUpForAzure`, with any Microsoft account. This gives you a "Default Directory". Expect to be asked for a phone number and a payment card to confirm who you are. Registering an app costs nothing, and you do not need to create any paid resource.
- **Join the Microsoft 365 Developer Program** at `https://aka.ms/joinM365DeveloperProgram`. Not everyone who joins is given a directory, so treat it as the second choice.

The account you use here owns the registration. It does not have to be the account you play Minecraft with.

## Step 2: register the app

1. Open `https://entra.microsoft.com` and sign in.
2. Go to **Entra ID**, then **App registrations**, then **New registration**.
3. **Name:** `MC Launcher`. Players see this name on Microsoft's consent page when they sign in. It can be changed later, so the working title is fine. Do not put "Minecraft" in it (see the rules below).
4. **Supported account types:** choose **Personal accounts only**. Minecraft accounts are personal Microsoft accounts, and Xbox sign-in only works through Microsoft's consumer sign-in. Choosing an option that includes work or school accounts adds nothing and is reported to cause errors.
5. Leave **Redirect URI** empty for now.
6. Select **Register**.
7. On the overview page that opens, copy the **Application (client) ID** and the **Directory (tenant) ID**. The form in step 4 may ask for both.

## Step 3: set it up as a desktop app

Still in the app's page:

1. Under **Manage**, open **Authentication**.
2. Select **Add a platform** (on newer portal layouts: **Add Redirect URI**), then **Mobile and desktop applications**.
3. Under custom redirect URIs, enter exactly `http://localhost` and confirm with **Configure**.
4. Under **Advanced settings**, set **Allow public client flows** to **Yes**, then **Save**.

Why these two settings:

- `http://localhost` is where Microsoft sends the browser back after sign-in. The launcher listens on a free port for that moment. Microsoft ignores the port for localhost addresses, so one entry covers every port. Do not add several entries that differ only in the port.
- Public client flows are needed for the fallback "sign in with a code on another device" (story E3-2).

Leave everything else as it is:

- **Do not create a client secret** under Certificates and secrets.
- **Do not add API permissions.** The launcher asks for `XboxLive.signin` at sign-in time. No source I read says it has to be added in the portal.

Microsoft recommends `127.0.0.1` over `localhost`, but `http://127.0.0.1` cannot be typed into this page. The launcher does not need it (E3-1): it sends the browser to `http://localhost` and listens on both addresses that `localhost` can mean.

## Step 4: ask for Minecraft API access

Apps registered after May 2023 have to be reviewed by hand before the Minecraft sign-in step accepts them.

1. Open `https://aka.ms/mce-reviewappid`. It leads to a Microsoft Forms page.
2. Fill it in and submit.

I could not read the form's questions from here, because the page only loads in a real browser. Have these ready, as they are what such a form would reasonably ask:

- the Application (client) ID and the Directory (tenant) ID from step 2;
- the app's name: `MC Launcher`;
- a contact email address that you read;
- a link to the project: the GitHub repository, which is public since 24 Dec 2026;
- a description. You can use this one:

> MC Launcher is a desktop launcher for Minecraft: Java Edition, for Windows first and later macOS and Linux. Players sign in with their own Microsoft account in the system browser (authorization code flow with PKCE, public client, no client secret). The launcher only starts the game for accounts that own it, downloads all game files from Mojang's servers and redistributes none, and keeps tokens in the operating system's credential store. It says in the app: "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft." It uses the Minecraft API to obtain the game session, read the player's profile, and let the player change their own skin and cape.

If the form asks something you are unsure how to answer, send me the question and I will draft the answer.

## What happens next

- **How long:** nobody states a turnaround. Plan for weeks, and hope for days.
- **How you find out:** I found no statement of how the result is announced. Watch the contact address you gave. We can also simply test: once the first sign-in code exists, an approved app gets a game token and an unapproved one gets an error.
- **Until then:** sign-in works through the Microsoft and Xbox steps and stops at the Minecraft step with a 403 error. Another developer reported the message "Invalid app registration, see https://aka.ms/AppRegInfo". Development does not wait for it: install and launch are built against the development demo launch (story E6-5).
- **No guarantee:** I found no official list of who gets approved. Other third-party launchers have gone through this form, but I cannot promise a hobby project is accepted.

You may come across advice that you must join the Xbox developer program (ID@Xbox) and publish a game to get this access. That comes from a community answer on Microsoft's Q&A site, not from Microsoft or Mojang, and it does not match the form route above. Ignore it unless the form itself says so.

## What to give me afterwards

- The **Application (client) ID**. It is safe to paste in the conversation and to commit: it is public by design.
- The date you sent the form, and later the date of the answer.

Never send or commit a client secret. If one was created by accident, delete it in the portal under Certificates and secrets.

## Rules to respect

These come from the Minecraft Usage Guidelines (`https://www.minecraft.net/en-us/usage-guidelines`), which you should read once yourself, since you are the one agreeing to them.

- **Name.** "You may not use the Minecraft name as the primary or dominant name or title." It may appear in a secondary title or description, as in the tagline. "MC Launcher" with "for Minecraft: Java Edition" underneath follows that.
- **No logos or art.** Do not use Minecraft's logo, fonts or textures in the app's own branding.
- **Disclaimer.** The guidelines ask for a prominent line "similar to" this, on the app and on every page about it: "NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT". The plan already puts that sentence in the app.
- **Say who you are.** Make clear who publishes the launcher and how to contact them. Chat and forum links do not count as a contact method.
- **Registering the app also means accepting** the Microsoft identity platform Terms of Use.

## Sources

Read on 24 Dec 2026:

- Microsoft Learn: [Register an application](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app), [Redirect URI restrictions](https://learn.microsoft.com/en-us/entra/identity-platform/reply-url), [Configure desktop apps](https://learn.microsoft.com/en-us/entra/identity-platform/scenario-desktop-app-registration), [Add a redirect URI](https://learn.microsoft.com/en-us/entra/identity-platform/how-to-add-redirect-uri), [What's new for authentication](https://learn.microsoft.com/en-us/entra/identity-platform/reference-breaking-changes) (the June 2024 directory rule)
- Minecraft: [Usage Guidelines](https://www.minecraft.net/en-us/usage-guidelines)
- Community, not official: Minecraft Wiki, [Microsoft authentication](https://minecraft.wiki/w/Microsoft_authentication) (the consumer sign-in requirement, the May 2023 rule, no secret needed); [minecraft-launcher-lib, Microsoft Login](https://minecraft-launcher-lib.readthedocs.io/en/latest/tutorial/microsoft_login.html) (new apps must apply through the form); a [Microsoft Q&A thread](https://learn.microsoft.com/en-us/answers/questions/5768276/how-to-get-xboxlive-signin-permission-for-azure-ap) of February 2026 (the 403 message, the ID@Xbox advice)

Not read, because the pages only load in a browser:

- the review form itself, so its questions are a guess;
- Minecraft's help article on the app review, `https://help.minecraft.net/hc/en-us/articles/16254801392141`. Open it before you fill in the form: it is the official word on who must apply and may state the waiting time.

The names of menus and buttons in Microsoft's portal change from time to time. If a label here does not match what you see, look for the closest one; the settings themselves are stable.
