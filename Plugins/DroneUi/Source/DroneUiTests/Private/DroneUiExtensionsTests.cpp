// Copyright 2026 etherFPV contributors. Apache-2.0.
/** Écran « Extensions », avec un faux simulateur : installer, échec, retirer, revenir. */
#include "DroneUiExtensions.h"
#include "DroneUiTestTools.h"
#include "HAL/FileManager.h"
#include "HAL/PlatformMisc.h"
#include "Misc/Paths.h"

#include <filesystem>
#include <fstream>

#if WITH_DEV_AUTOMATION_TESTS
namespace
{
using enum EDroneUiAction;

/** Répond au Poll suivant, avec les listes prévues par l'essai. */
class FFakeExtensions : public IDroneUiExtensions
{
public:
	TArray<FDroneUiExtension> Found, Present, After;
	bool bCanChange = true, bAsked = false;
	FString Answer;
	/** Demandes, dans l'ordre. */
	TArray<FString> Asked;

	virtual FString Folder() const override { return TEXT("/jeu/a-installer"); }
	virtual const TArray<FDroneUiExtension>& Offers() const override { return Found; }
	virtual const TArray<FDroneUiExtension>& Installed() const override { return Present; }
	virtual bool CanChange() const override { return bCanChange; }
	virtual void Read() override { bAsked = true; }
	virtual void Install(const FDroneUiExtension& Offer, bool bOlderConfirmed) override { Ask(TEXT("installer ") + Offer.Archive + TEXT(" ") + LexToString(Offer.Shown[0]) + (bOlderConfirmed ? TEXT(" ancienne") : TEXT(""))); }
	virtual void Remove(const FString& Id) override { Ask(TEXT("retirer ") + Id); }
	virtual void Restore(const FString& Id) override { Ask(TEXT("revenir ") + Id); }
	virtual TOptional<FString> Poll() override
	{
		if (!bAsked)
		{
			return {};
		}
		bAsked = false;
		if (Answer.IsEmpty() && Asked.Num())
		{
			Present = After;
		}
		return Answer;
	}

private:
	void Ask(const FString& What)
	{
		Asked.Add(What);
		bAsked = true;
	}
};

FDroneUiExtension Friend(const TCHAR* Version)
{
	FDroneUiExtension E;
	E.Id = TEXT("ami.meteo");
	E.Name = TEXT("Vents d'ami");
	E.NameEn = TEXT("Friend's winds");
	E.Author = TEXT("Ami");
	E.Version = Version;
	E.Maker = EDroneUiMaker::Community;
	E.Bytes = 1'234'567;
	E.Adds = { { TEXT("weather"), TEXT("Doux"), TEXT("Gentle") } };
	return E;
}

FDroneUiExtension Offer(const TCHAR* Version)
{
	FDroneUiExtension E = Friend(Version);
	E.Archive = TEXT("/jeu/a-installer/ami.dext");
	E.File = TEXT("ami.dext");
	E.Shown.Init(7, 32);
	return E;
}

struct FStage
{
	TSharedRef<FFakeExtensions> Game = MakeShared<FFakeExtensions>();
	FDroneUiExtensionsScreen Screen;

	explicit FStage(TArray<FDroneUiExtension> Found = {}, TArray<FDroneUiExtension> Present = {}, const TCHAR* Language = TEXT("fr"))
		: Screen(Game, DroneUiLoadTexts(*(FString(TEXT("extensions.")) + Language)), FString(Language) == TEXT("en"))
	{
		Game->Found = MoveTemp(Found);
		Game->Present = MoveTemp(Present);
		Screen.Open();
		Screen.Tick();
	}
	bool Play(std::initializer_list<EDroneUiAction> Actions)
	{
		bool bStays = true;
		for (const EDroneUiAction Action : Actions)
		{
			bStays = Screen.Do(Action);
		}
		return bStays;
	}
	FString Sheet() const { return FString::Join(Screen.Details(), TEXT("\n")); }
};
}

DRONEUI_TEST(FDroneUiExtensionsInstallTest, "DroneUi.ExtensionsInstaller")

/** Rien ne part sans une seconde validation, sur une ligne qui n'est pas choisie d'avance. */
bool FDroneUiExtensionsInstallTest::RunTest(const FString&)
{
	FStage S({ Offer(TEXT("1.0.0")) });
	S.Game->After = { Friend(TEXT("1.0.0")) };
	for (const TCHAR* Part : { TEXT("personne ne l’a vérifiée"), TEXT("non vérifié : Ami"), TEXT("1,2 Mo"), TEXT("météo Doux") })
	{
		TestTrue(Part, S.Sheet().Contains(Part));
	}
	S.Play({ Accept, Accept });
	TestTrue(TEXT("mise en garde"), S.Screen.Subtitle().Contains(TEXT("Personne n’a vérifié")));
	TestTrue(TEXT("la fiche reste visible"), S.Sheet().Contains(TEXT("Ami")));
	S.Play({ Accept });
	TestEqual(TEXT("« Annuler » est choisi d'avance"), S.Game->Asked.Num(), 0);
	// L'archive change pendant la confirmation : c'est ce qui a été montré qui part.
	S.Play({ Accept, Down });
	S.Game->Found[0].Shown.Init(9, 32);
	S.Play({ Accept });
	TestEqual(TEXT("demande"), FString::Join(S.Game->Asked, TEXT("|")), FString(TEXT("installer /jeu/a-installer/ami.dext 7")));
	TestTrue(TEXT("en cours"), S.Screen.IsBusy() && S.Screen.Subtitle().Contains(TEXT("Installation")));
	TestTrue(TEXT("ne s'annule pas"), S.Screen.Subtitle().Contains(TEXT("ne s’annule pas")));
	S.Play({ Accept, Down, Accept });
	TestEqual(TEXT("une seule demande"), S.Game->Asked.Num(), 1);
	S.Screen.Tick();
	TestTrue(TEXT("dit"), !S.Screen.IsBusy() && S.Screen.Subtitle().Contains(TEXT("1.0.0 est installée")));
	TestEqual(TEXT("dans la liste, avec l'archive"), S.Screen.Rows().Num(), 3);

	// Plus ancienne : dit avant de confirmer.
	FDroneUiExtension Older = Offer(TEXT("1.0.0"));
	Older.Newer = TEXT("1.10.0");
	FStage Again({ Older });
	Again.Play({ Accept, Accept });
	TestTrue(TEXT("mise en garde, plus ancienne"), Again.Screen.Subtitle().Contains(TEXT("plus ancienne que la 1.10.0")));
	Again.Play({ Down, Accept });
	TestTrue(TEXT("confirmée"), Again.Game->Asked.Num() == 1 && Again.Game->Asked[0].EndsWith(TEXT("7 ancienne")));
	return true;
}

DRONEUI_TEST(FDroneUiExtensionsRefusalTest, "DroneUi.ExtensionsRefus")

/** Un échec se dit, une archive refusée ne s'installe pas, et rien ne change pendant un vol. */
bool FDroneUiExtensionsRefusalTest::RunTest(const FString&)
{
	FDroneUiExtension Bad;
	Bad.Archive = TEXT("/jeu/a-installer/piege.dext");
	Bad.File = TEXT("piege.dext");
	Bad.State = EDroneUiExtensionState::Refused;
	Bad.Problem = TEXT("cette extension demande le jeu 9.0.0 ou plus récent");
	FStage S({ Offer(TEXT("1.0.0")), Bad });
	TestTrue(TEXT("nom du fichier"), S.Screen.Rows()[1].Label == TEXT("piege.dext") && S.Screen.Rows()[1].Value == TEXT("refusée"));
	S.Play({ Down, Accept });
	TestTrue(TEXT("raison"), S.Sheet().Contains(TEXT("demande le jeu 9.0.0")));
	TestEqual(TEXT("seul choix : retour"), S.Screen.Rows().Num(), 1);
	S.Play({ Back, Up });

	S.Game->bCanChange = false;
	S.Play({ Accept, Accept });
	TestTrue(TEXT("refusé en vol"), S.Screen.Subtitle().Contains(TEXT("Quitte d’abord")));
	S.Game->bCanChange = true;
	S.Play({ Accept, Down });
	S.Game->bCanChange = false;
	S.Play({ Accept });
	TestEqual(TEXT("refusé aussi à la confirmation"), S.Game->Asked.Num(), 0);

	S.Game->bCanChange = true;
	S.Game->Answer = TEXT("plus de place");
	S.Play({ Accept });
	S.Screen.Tick();
	TestTrue(TEXT("échec dit"), S.Screen.Subtitle().Contains(TEXT("plus de place")));
	TestEqual(TEXT("rien d'installé"), S.Game->Present.Num(), 0);
	return true;
}

DRONEUI_TEST(FDroneUiExtensionsRemoveTest, "DroneUi.ExtensionsRetirer")

bool FDroneUiExtensionsRemoveTest::RunTest(const FString&)
{
	FDroneUiExtension Old = Friend(TEXT("1.1.0"));
	Old.Backup = TEXT("1.0.0");
	{
		FStage S({}, { Old });
		S.Play({ Accept });
		TestTrue(TEXT("version de secours"), S.Screen.Rows()[0].Label.Contains(TEXT("1.0.0")));
		S.Play({ Accept, Down, Accept });
		TestEqual(TEXT("revenir"), FString::Join(S.Game->Asked, TEXT("|")), FString(TEXT("revenir ami.meteo")));
	}
	FStage S({}, { Old });
	S.Play({ Accept, Down, Accept });
	TestTrue(TEXT("records gardés"), S.Screen.Subtitle().Contains(TEXT("records sont gardés")));
	S.Play({ Down, Accept });
	TestEqual(TEXT("retirer"), FString::Join(S.Game->Asked, TEXT("|")), FString(TEXT("retirer ami.meteo")));
	// Le pilote peut partir ; à son retour, le résultat est là.
	TestFalse(TEXT("quitte l'écran"), S.Play({ Back }));
	S.Screen.Open();
	S.Screen.Tick();
	TestEqual(TEXT("il ne reste que « Chercher »"), S.Screen.Rows().Num(), 1);
	TestTrue(TEXT("liste vide expliquée"), S.Sheet().Contains(TEXT("Aucune extension")));

	// Abîmée : dite, avec quoi faire.
	Old.State = EDroneUiExtensionState::Damaged;
	Old.Problem = TEXT("extension abîmée");
	FStage Hurt({}, { Old });
	TestTrue(TEXT("abîmée"), Hurt.Screen.Rows()[0].Value == TEXT("abîmée") && Hurt.Sheet().Contains(TEXT("réinstalle")));
	return true;
}

DRONEUI_TEST(FDroneUiExtensionsTextsTest, "DroneUi.ExtensionsTextes")

/** Les deux langues ont les mêmes clés ; les noms d'un inconnu restent courts et sur une ligne. */
bool FDroneUiExtensionsTextsTest::RunTest(const FString&)
{
	const FDroneUiTexts French = DroneUiLoadTexts(TEXT("extensions.fr")), English = DroneUiLoadTexts(TEXT("extensions.en"));
	TestEqual(TEXT("clés"), FDroneUiTexts::Differences(French, English).Num(), 0);
	FDroneUiExtension Long = Offer(TEXT("1.0.0"));
	Long.Name = Long.NameEn = TEXT("{nom}\n") + FString::ChrN(500, TEXT('x'));
	Long.Adds.Init({ TEXT("futur"), Long.Name, Long.Name }, 200);
	for (const TCHAR* Language : { TEXT("fr"), TEXT("en") })
	{
		FStage S({ Long }, {}, Language);
		const FString Name = S.Screen.Rows()[0].Label;
		TestTrue(TEXT("nom court"), Name.Len() <= 40 && !Name.Contains(TEXT("\n")) && Name.StartsWith(TEXT("{nom}")));
		TestTrue(TEXT("liste bornée"), S.Screen.Details().Num() < 12 && S.Screen.Details().Last().Contains(TEXT("194")));
		S.Play({ Accept, Accept });
		TestTrue(TEXT("titre"), S.Screen.Title().Len() < 80);
	}
	return true;
}

DRONEUI_TEST(FDroneUiExtensionsHomeTest, "DroneUi.ExtensionsAccueil")

/** Depuis l'accueil : les gestes vont à la page, une installation quittée se finit, et le contenu reste annoncé « communauté ». */
bool FDroneUiExtensionsHomeTest::RunTest(const FString&)
{
	const TSharedRef<FFakeExtensions> Game = MakeShared<FFakeExtensions>();
	Game->Found = { Offer(TEXT("1.0.0")) };
	const TSharedRef<FDroneUiFakeBackend> Fake = MakeShared<FDroneUiFakeBackend>();
	Fake->FakeEntries = { EDroneUiEntry::Extensions, EDroneUiEntry::Lessons, EDroneUiEntry::Fly };
	Fake->bLessonsRead = true;
	Fake->FakeMaps[0].bCommunity = true;
	FDroneUiModel M(Fake, DroneUiLoadTexts(TEXT("fr")));
	M.LoadTexts = [](const FString& Language) { return DroneUiLoadTexts(*Language); };
	const auto Keys = EDroneUiInput::Keyboard;
	M.Do(Accept, Keys);
	TestTrue(TEXT("sans extensions, l'accueil le dit"), !M.Extensions() && M.Subtitle().Contains(TEXT("pas encore prêt")));
	Fake->FakeExtensions = Game;
	M.Do(Accept, Keys);
	M.Tick(1);
	if (!TestTrue(TEXT("page ouverte"), M.Extensions().IsValid()))
	{
		return false;
	}
	TestTrue(TEXT("textes lus"), M.Extensions()->Title().Contains(TEXT("xtension")));
	for (const EDroneUiAction Action : { Accept, Accept, Down, Accept })
	{
		M.Do(Action, Keys);
	}
	TestEqual(TEXT("demande"), Game->Asked.Num(), 1);
	TestEqual(TEXT("l'accueil n'a pas bougé"), M.Selected(), 0);
	M.Do(Back, Keys);
	TestTrue(TEXT("page quittée"), !M.Extensions() && M.Screen() == EDroneUiScreen::Home);
	Game->After = { Friend(TEXT("1.0.0")) };
	// Les fichiers changent encore : ni leçon, ni vol ne part.
	M.Do(Down, Keys);
	M.Do(Accept, Keys);
	M.Do(Accept, Keys);
	if (!TestTrue(TEXT("leçon refusée, et dit pourquoi"), M.Screen() == EDroneUiScreen::Lessons && Fake->Flights == 0 && M.Subtitle().Contains(TEXT("Attends la fin"))))
	{
		return false;
	}
	M.Do(Back, Keys);
	M.Do(Down, Keys);
	DroneUiToPreFlight(M);
	for (int32 i = 0; i < DroneUiChoiceRows; ++i)
	{
		M.Do(Down, Keys);
	}
	TestTrue(TEXT("dit pourquoi"), M.Verdict().Detail.Contains(TEXT("Attends la fin")));
	M.Do(Accept, Keys);
	if (!TestTrue(TEXT("aucun départ pendant l'installation"), Fake->Flights == 0 && !M.IsLoading()))
	{
		return false;
	}
	const uint32 Before = M.Revision();
	M.Tick(2);
	TestEqual(TEXT("finie sans la page"), Game->Present.Num(), 1);
	TestTrue(TEXT("l'écran se redessine"), M.Revision() != Before && !M.Verdict().Detail.Contains(TEXT("Attends la fin")));
	const TArray<FDroneUiModel::FRow> Rows = M.Rows();
	TestTrue(TEXT("communauté, avant le vol"), Rows[(int32)EDroneUiRow::Map].Value.Contains(TEXT("communauté")));
	TestFalse(TEXT("rien de plus sur les autres"), Rows[(int32)EDroneUiRow::Drone].Value.Contains(TEXT("communauté")));
	M.Do(Accept, Keys);
	TestEqual(TEXT("le vol part ensuite"), Fake->Flights, 1);
	return true;
}

DRONEUI_TEST(FDroneUiIsolationTest, "DroneUi.Isolement")

/** Un essai du vrai jeu ne part que si tous ses dossiers sont dans celui du projet, ou marqués par un script. */
bool FDroneUiIsolationTest::RunTest(const FString&)
{
	const FString Project = FPaths::ConvertRelativePathToFull(FPaths::ProjectDir());
	const FString Player = FPlatformMisc::GetEnvironmentVariable(TEXT("HOME")) / TEXT(".local/share/drone-simul");
	auto Right = [](const FString& Folder) { return DroneUiIsIsolated(*(TEXT("jeu -DroneProfil=\"") + Folder + TEXT("\" -game"))); };
	TestTrue(TEXT("sans l'option : dossiers donnés par scripts/ui.sh"), DroneUiIsIsolated(TEXT("jeu -game")));
	TestTrue(TEXT("dans le projet"), Right(Project / TEXT("travail/ui/profil")));
	TestFalse(TEXT("profil du joueur"), Right(Player));
	TestFalse(TEXT("sorti du projet par « .. »"), Right(Project / TEXT("travail/../../profil")));
	TestFalse(TEXT("dossier voisin au nom proche"), Right(Project.LeftChop(1) + TEXT("-autre/profil")));
	// Un lien du projet qui mène chez le joueur.
	const FString Link = Project / TEXT("travail/ui/lien");
	IFileManager::Get().Delete(*Link);
	std::error_code Error;
	std::filesystem::create_directory_symlink(TCHAR_TO_UTF8(*FPaths::GetPath(Player)), TCHAR_TO_UTF8(*Link), Error);
	TestTrue(TEXT("lien posé"), !Error);
	TestFalse(TEXT("lien vers le joueur"), Right(Link / TEXT("drone-simul")));
	std::filesystem::remove(TCHAR_TO_UTF8(*Link), Error);
	// Hors du projet, seule la marque ouvre, et pas celle d'un dossier parent.
	const std::filesystem::path Away = std::filesystem::temp_directory_path() / TCHAR_TO_UTF8(*FGuid::NewGuid().ToString());
	const FString Marked = UTF8_TO_TCHAR(Away.c_str());
	std::filesystem::create_directories(Away / "profil", Error);
	TestFalse(TEXT("ailleurs, sans marque"), Right(Marked));
	std::ofstream(Away / ".essai-drone-simul").flush();
	TestTrue(TEXT("ailleurs, marqué"), Right(Marked));
	TestFalse(TEXT("marque du parent"), Right(Marked / TEXT("profil")));
	std::filesystem::remove_all(Away, Error);
	return true;
}
#endif
