// Copyright 2026 etherFPV contributors. Apache-2.0.
using UnrealBuildTool;

public class DroneSimul : ModuleRules
{
	public DroneSimul(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Engine" });
		// Jeu empaqueté : fichiers que l'éditeur prend dans le dépôt. Rust et Betaflight lisent les leurs hors du .pak.
		// Les autres extensions sont livrées à part.
		if (Target.Type == TargetType.Game)
		{
			PrivateDependencyModuleNames.Add("PakFile");
			foreach (string Dossier in new[] { "Simulateur", "Betaflight", "extensions/etherfpv.base" })
			{
				RuntimeDependencies.Add("$(ProjectDir)/" + Dossier + "/...", StagedFileType.NonUFS);
			}
			RuntimeDependencies.Add("$(ProjectDir)/Plugins/DroneUi/Resources/...", StagedFileType.UFS);
			RuntimeDependencies.Add("$(ProjectDir)/Plugins/DroneSim/Resources/...", StagedFileType.UFS);
		}
	}
}
