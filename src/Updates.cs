using System;
using System.Globalization;
using System.IO;
using System.Net;
using System.Text;
using System.Text.RegularExpressions;

namespace EdgeManager
{
    /// <summary>Résultat d'une recherche de mise à jour.</summary>
    public sealed class UpdateInfo
    {
        public bool Ok, Newer;
        public string Latest = "", Date = "", ReleaseUrl = "", Error = "";
    }

    /// <summary>
    /// Recherche d'une nouvelle version, uniquement quand l'utilisateur clique sur le bouton : une seule requête à l'API
    /// publique de GitHub (dernière version publiée du dépôt), sans identifiant ni donnée sur le poste.
    /// </summary>
    public static class Updates
    {
        const string Repo = "HellOptimizer/edge-manager";
        public const string DownloadUrl = "https://helloptimizer.fr/download/edge-manager";
        public const string SupportUrl = "https://helloptimizer.fr/soutenir?utm_source=edge-manager&utm_medium=logiciel&utm_campaign=soutenir";

        public static UpdateInfo Check(string current)
        {
            try
            {
                ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
                var request = (HttpWebRequest)WebRequest.Create("https://api.github.com/repos/" + Repo + "/releases/latest");
                request.UserAgent = "edge-manager/" + current;
                request.Accept = "application/vnd.github+json";
                request.Timeout = 8000;
                request.ReadWriteTimeout = 8000;
                string body;
                using (var response = (HttpWebResponse)request.GetResponse())
                using (var reader = new StreamReader(response.GetResponseStream(), Encoding.UTF8))
                    body = reader.ReadToEnd();
                string tag = Field(body, "tag_name");
                Version latest = Parse(tag);
                if (latest == null) return Fail("Aucune version publiée n'a été trouvée sur GitHub.");
                string date = Field(body, "published_at") ?? "";
                return new UpdateInfo
                {
                    Ok = true,
                    Latest = latest.ToString(3),
                    Newer = latest > (Parse(current) ?? new Version(0, 0, 0)),
                    Date = date.Length >= 10 ? date.Substring(0, 10) : "",
                    ReleaseUrl = "https://github.com/" + Repo + "/releases/tag/" + tag
                };
            }
            catch (WebException ex)
            {
                var response = ex.Response as HttpWebResponse;
                if (response == null) return Fail("GitHub ne répond pas : vérifiez la connexion à Internet.");
                int code = (int)response.StatusCode;
                if (code == 403) return Fail("GitHub limite les recherches pour le moment : réessayez dans une heure.");
                if (code == 404) return Fail("Aucune version publiée n'a été trouvée sur GitHub.");
                return Fail("GitHub a répondu par une erreur " + code + " : réessayez plus tard.");
            }
            catch (Exception)
            {
                return Fail("La réponse de GitHub est illisible : réessayez plus tard.");
            }
        }

        /// <summary>« 2027-01-15 » → « 15 janvier 2027 ».</summary>
        public static string FrenchDate(string iso)
        {
            DateTime d;
            return DateTime.TryParseExact(iso, "yyyy-MM-dd", CultureInfo.InvariantCulture, DateTimeStyles.None, out d)
                ? d.ToString("d MMMM yyyy", new CultureInfo("fr-FR")) : iso;
        }

        // Le JSON de GitHub est lu par expression régulière : deux champs texte suffisent, sans dépendance de plus.
        static string Field(string json, string name)
        {
            var m = Regex.Match(json, "\"" + name + "\"\\s*:\\s*\"([^\"]*)\"");
            return m.Success ? m.Groups[1].Value : null;
        }

        static Version Parse(string text)
        {
            var m = Regex.Match(text ?? "", @"(\d+)\.(\d+)(?:\.(\d+))?");
            if (!m.Success) return null;
            return new Version(int.Parse(m.Groups[1].Value), int.Parse(m.Groups[2].Value),
                m.Groups[3].Success ? int.Parse(m.Groups[3].Value) : 0);
        }

        static UpdateInfo Fail(string message)
        {
            return new UpdateInfo { Error = message };
        }
    }
}
