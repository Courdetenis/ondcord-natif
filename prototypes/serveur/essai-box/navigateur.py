"""Ouvre la page de diagnostic dans Chromium, lance le test et affiche ses résultats."""
import os
import sys

from selenium import webdriver
from selenium.webdriver.common.by import By
from selenium.webdriver.support.ui import WebDriverWait

options = webdriver.ChromeOptions()
for option in (
    "--headless=new",
    "--no-sandbox",
    "--disable-dev-shm-usage",
    "--ignore-certificate-errors",
    "--host-resolver-rules=MAP cdn.jsdelivr.net 203.0.113.2",
):
    options.add_argument(option)
navigateur = webdriver.Chrome(options, webdriver.ChromeService("/usr/bin/chromedriver"))
try:
    navigateur.get(sys.argv[1])
    navigateur.find_element(By.ID, "code").send_keys(os.environ["ONDCORD_CODE_ACCES"])
    navigateur.find_element(By.ID, "lancer").click()
    WebDriverWait(navigateur, 120).until(
        lambda n: "Terminé." in n.find_element(By.ID, "resultats").text
    )
    print(navigateur.find_element(By.ID, "resultats").text)
finally:
    navigateur.quit()
